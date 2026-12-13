import { createEffect, createMemo, createSignal, For, Index, on, onCleanup, onMount, Show } from "solid-js";
import { loadState, send, simulated, state } from "../../data";
import { useItems } from "../../doing/items";
import { itemOfTicket, sessionTitle, stepName } from "../../doing/rules";
import { fullDate, plainDate, projectName, when } from "../../format";
import type { Command } from "../../gen/Command";
import type { History } from "../../gen/History";
import type { JournalHit } from "../../gen/JournalHit";
import type { Session } from "../../gen/Session";
import type { SessionState } from "../../gen/SessionState";
import type { Key } from "../../i18n";
import { t } from "../../i18n";
import { http } from "../../net";
import { href, navigate, param } from "../../router";
import { Icon } from "../../shell/Icon";
import { inScope, underWay } from "../../shell/scope";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Empty } from "../../ui/Empty";
import { ErrorCard } from "../../ui/ErrorCard";
import { Mark } from "../../ui/Mark";
import { PageHeader } from "../../ui/PageHeader";
import { Row } from "../../ui/Row";
import { Skeleton } from "../../ui/Skeleton";
import { TipOfDay } from "../../ui/TipOfDay";
import { archiveSession, duplicateSession } from "../session/branch";
import { plainText } from "../session/md";
import { RoutineList } from "../shared/Routines";
import { retries } from "./retries";
import { slotState } from "./slots";
import { Tasks } from "./Tasks";
import "./sessions.css";

const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};

/** The views of the list: what runs, what waits for the person, what is over. */
type View = "running" | "mine" | "done";
const VIEWS: { id: View; label: Key; has: (s: Session) => boolean }[] = [
  { id: "running", label: "sessions.f.running", has: underWay },
  { id: "mine", label: "sessions.f.mine", has: (s) => s.state === "waiting" || s.state === "failed" },
  // A session at rest has ended its turn: it is finished for the person until a new message.
  {
    id: "done",
    label: "sessions.f.done",
    has: (s) => !underWay(s) && (s.state === "done" || s.state === "idle"),
  },
];
/** Rows built at first, then as many more each time the end of the list nears. */
const PAGE = 30;
/** The sessions the journal finds in the conversations per page. */
const HITS = 20;

/** When the session last moved: its end, its last step, its start. */
const moved = (s: Session) => s.ended_at ?? s.doing?.at ?? s.started_at;
/** What waits for the person first, then what works, then the queue; the rest by its last move. */
const RANK: Partial<Record<SessionState, number>> = { waiting: 0, working: 1, queued: 2 };
const rank = (s: Session) => RANK[s.state] ?? 3;
/** The date of its line: none while it waits in the queue. */
const last = (s: Session) => (s.state === "queued" ? 0 : moved(s));

/** The title the pilot gives to the framing of an item: « Cadrage · its title ». */
const FRAMING = /^(?:Cadrage|Framing) · (.+)$/;

/** A session the pilot started for an item: it stays behind « Automatic » until asked. */
const automatic = (s: Session) => itemOfTicket(s.ticket) !== null;

/** The item a session of the pilot serves, as `project\0id`; null for a session of the person. */
const itemKey = (s: Session): string | null => {
  const id = itemOfTicket(s.ticket);
  return id ? `${s.project}\u0000${id}` : null;
};

/** The sessions of one item follow the first of them, so the pilot's work reads under the item it serves. */
function byItem(rows: Session[]): Session[] {
  const groups = new Map<string, Session[]>();
  const out: (Session | Session[])[] = [];
  for (const s of rows) {
    const key = itemKey(s);
    const group = key ? groups.get(key) : undefined;
    if (group) group.push(s);
    else if (key) {
      const fresh = [s];
      groups.set(key, fresh);
      out.push(fresh);
    } else out.push(s);
  }
  return out.flat();
}

/** A line under its item: what it did for it, the title of the item not said again. */
function underItem(s: Session, name: string, item: string): string {
  if (FRAMING.test(s.title.trim())) return t("sessions.sub_framing");
  const step = stepName(s.title);
  if (step)
    return step.step
      ? t("sessions.sub_step", { n: step.n, of: step.of, step: step.step })
      : t("sessions.sub_step_n", { n: step.n, of: step.of });
  if (name === item) return t("sessions.sub_work");
  return name.startsWith(`${item} · `) ? name.slice(item.length + 3) : name;
}

/** What the pilot glues to the title of a session it starts for a goal. */
const OBJECTIVE = /\s*\(objective: [^)]*\)\s*$/;

/** The title of a line, never « untitled »: its own (else its first prompt, from the daemon), its item's, else the day it started. */
function nameOf(s: Session, items: { id: string; project: string; title: string }[]) {
  const framing = FRAMING.exec(s.title.trim());
  const name = (framing ? t("sessions.framing_of", { title: framing[1] ?? "" }) : sessionTitle(s, items, ""))
    .replace(OBJECTIVE, "")
    .trim();
  return (
    name.replace(/`|\*\*/g, "") ||
    t("sessions.untitled_on", { date: plainDate(s.started_at || Date.now() / 1000) })
  );
}

/** What can be done on a session: open it, resume or retry it, stop it while it works. */
const actionsOf = defineActions("session", (s: Session, name: string): Act[] => {
  const page = `/session?s=${s.id}`;
  const open = () => navigate(page);
  const act = (cmd: Command, message: string, undo?: Command) => {
    void send(cmd);
    toast(message, { undo: undo ? () => void send(undo) : undefined });
  };
  const out: Act[] = [
    { id: "open", label: t("sessions.a.open"), keys: "Enter", run: open, href: href(page) },
  ];
  if (s.state === "paused")
    out.push({
      id: "resume",
      label: t("sessions.a.resume"),
      run: () =>
        act({ cmd: "resume_session", id: s.id }, t("sessions.m.resume", { title: name }), {
          cmd: "pause_session",
          id: s.id,
        }),
    });
  else if (s.state === "failed")
    out.push({
      id: "retry",
      label: t("sessions.a.retry"),
      run: () => act({ cmd: "retry", id: s.id }, t("sessions.m.retry", { title: name })),
    });
  else if (s.state === "idle" || s.state === "done")
    out.push({ id: "resume", label: t("sessions.a.resume"), run: open, href: href(page) });
  if (s.state === "queued")
    out.push({
      id: "now",
      label: t("sessions.a.now"),
      run: () =>
        act({ cmd: "start_now", id: s.id }, t("sessions.m.now", { title: name }), {
          cmd: "pause_session",
          id: s.id,
        }),
    });
  if (s.state === "working")
    out.push({
      id: "stop",
      label: t("sessions.a.stop"),
      run: () =>
        act(
          { cmd: "session", session: s.id, command: { type: "interrupt" } },
          t("sessions.run_interrupted", { name }),
        ),
    });
  out.push(
    {
      id: "duplicate",
      label: t("sessions.a.duplicate"),
      icon: "plus",
      secondary: true,
      run: () => void duplicateSession(s.id, t("sessions.m.duplicate_failed")),
    },
    {
      id: "archive",
      label: t("sessions.a.archive"),
      icon: "archive",
      secondary: true,
      run: () => archiveSession(s.id, t("sessions.m.archived", { title: name })),
    },
  );
  return out;
});

/** The actions every picked session offers, each run on all of them; opening stays one at a time. */
const groupActsOf = defineActions("sessions", (group: Session[], name: (s: Session) => string): Act[] => {
  const each = group.map((s) => actionsOf(s, name(s)).filter((a) => !a.href));
  const first = each[0] ?? [];
  return first
    .filter((a) => each.every((acts) => acts.some((b) => b.id === a.id)))
    .map((a) => ({
      ...a,
      label: `${a.label} (${group.length})`,
      keys: undefined,
      run: () => {
        for (const acts of each) acts.find((b) => b.id === a.id)?.run();
      },
    }));
});

/** Text as the filter compares it: lower case, without accents. */
const fold = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

/** Changes one parameter of the address, without a new entry in the history. */
function setParam(name: string, value: string | null): void {
  const u = new URL(location.href);
  if (value) u.searchParams.set(name, value);
  else u.searchParams.delete(name);
  navigate(u.pathname + u.search, { replace: true });
}

/**
 * The places taken, in the bar; the cards per project and host open under it. Only a session that works holds a
 * place: one that waits for you or for its turn, or whose tasks alone run in the background, holds none, though it
 * is still under way (`underWay`). Past the total, the rest is said to wait in line.
 */
function Places() {
  const projects = () => state.projects.filter((p) => inScope(p.id));
  const host = () => state.hosts[0];
  const counted = () => (host() ? state.sessions : state.sessions.filter((s) => inScope(s.project)));
  const runs = () => counted().filter((s) => s.state === "working").length;
  const cap = () => host()?.slots ?? projects().reduce((n, p) => n + p.slots, 0);
  const queued = () => counted().filter((s) => s.state === "queued").length + Math.max(0, runs() - cap());
  const full = () =>
    projects().some((p) =>
      ["full", "over"].includes(
        slotState(state.sessions.filter((s) => s.project === p.id && s.state === "working").length, p.slots),
      ),
    );
  return (
    <details class="places-line">
      <summary classList={{ warn: full() }}>
        {queued() > 0
          ? t("sessions.places_queue", { n: Math.min(runs(), cap()), cap: cap(), q: queued() })
          : t("sessions.places_line", { n: runs(), cap: cap() })}
      </summary>
      <div class="places">
        <For each={projects()}>
          {(p) => {
            const used = () =>
              state.sessions.filter((s) => s.project === p.id && s.state === "working").length;
            const u = () => Math.min(used(), p.slots);
            const st = () => slotState(used(), p.slots);
            return (
              <div class="pl">
                <b>
                  <span class={`pdot p${p.color}`} />
                  {projectName(p.id)}
                </b>
                <Show
                  when={st() !== "uncapped"}
                  fallback={<span class="num">{t("sessions.uncapped", { n: used() })}</span>}
                >
                  <span class="num" classList={{ full: st() === "full" || st() === "over" }}>
                    {t("sessions.places", { u: u(), cap: p.slots })}
                    <Show when={st() === "over"}> · +{used() - p.slots}</Show>
                  </span>
                  <span class="slots">
                    <For each={Array.from({ length: p.slots })}>
                      {(_, i) => <i classList={{ on: i() < u() }} />}
                    </For>
                  </span>
                </Show>
                <a href={href("/settings")}>
                  {st() === "over"
                    ? t("sessions.over", { n: used() - p.slots })
                    : st() === "full"
                      ? t("sessions.full")
                      : t("sessions.tune")}
                </a>
              </div>
            );
          }}
        </For>
        <Show when={host()}>
          {(h) => (
            <div class="pl">
              <b>
                <Icon name="server" />
                {h().name}
              </b>
              <span class="num">
                {t("sessions.total", { n: Math.min(runs(), h().slots), cap: h().slots })}
                <Show when={queued() > 0}> · {t("sessions.queued_n", { n: queued() })}</Show>
              </span>
              <span class="slots">
                <For each={Array.from({ length: h().slots })}>
                  {(_, i) => <i classList={{ on: i() < runs() }} />}
                </For>
              </span>
              <a href={href("/settings/system")}>{t("sessions.cpu", { n: h().cpu_pct })}</a>
            </div>
          )}
        </Show>
      </div>
    </details>
  );
}

function Line(props: {
  s: Session;
  /** Under the line of its item. */
  sub?: boolean;
  title: string;
  retried?: number;
  selected: boolean;
  picked: boolean;
  menu: ReturnType<ReturnType<typeof useActionMenu<Session>>["on"]>;
  onMore: (el: HTMLElement) => void;
}) {
  const s = () => props.s;
  const p = () => state.projects.find((x) => x.id === s().project);
  const label = () => t(`sessions.s.${s().state}` as Key);
  return (
    <div
      class="ses-row"
      classList={{ picked: props.picked, sub: props.sub }}
      data-id={s().id}
      {...props.menu}
    >
      <Row
        onMore={props.onMore}
        title={props.title}
        status={<span class={`st ${ST[s().state]}`} role="img" aria-label={label()} title={label()} />}
        project={
          <>
            <span class={`pdot p${p()?.color ?? 0}`} />
            {projectName(s().project)}
          </>
        }
        meta={
          <span title={last(s()) ? fullDate(last(s())) : undefined}>
            <Show when={props.retried}>{(n) => <>{t("sessions.retried", { n: n() })} · </>}</Show>
            {when(last(s()))}
          </span>
        }
        onOpen={() => navigate(`/session?s=${s().id}`)}
        selected={props.selected}
        actions={
          <For each={actionsOf(s(), props.title).filter((a) => !a.secondary)}>
            {(a) =>
              a.href ? (
                <a class="btn sm ghost" href={a.href}>
                  {a.label}
                </a>
              ) : (
                <button class="btn sm ghost" type="button" onClick={() => a.run()}>
                  {a.label}
                </button>
              )
            }
          </For>
        }
      />
    </div>
  );
}

/** The lines while the first snapshot comes: the shape of the list, never an empty zone. */
const WIDTHS = ["44%", "62%", "36%", "54%", "48%", "30%", "58%", "40%", "50%", "34%", "56%", "42%"];
function Placeholders() {
  return (
    <For each={WIDTHS}>
      {(w) => (
        <div class="ui-row ses-skel" aria-hidden="true">
          <Skeleton width="14px" height="14px" />
          <span class="ui-row-title">
            <Skeleton width={w} />
          </span>
          <span class="ui-row-proj">
            <Skeleton width="96px" />
          </span>
          <span class="ui-row-meta">
            <Skeleton width="64px" />
          </span>
        </div>
      )}
    </For>
  );
}

export default function Sessions() {
  const items = useItems();
  // A memo: opening a session (`?s=`) changes the address, not the list, whose lines keep their place and focus.
  const view = createMemo((): View | "planned" | null => {
    const f = param("filter") ?? param("f");
    return f === "planned" || VIEWS.some((v) => v.id === f) ? (f as View | "planned") : null;
  });
  const [query, setQuery] = createSignal(param("q") ?? "");
  const [account, setAccount] = createSignal("");
  const scoped = createMemo(() => state.sessions.filter((s) => inScope(s.project)));
  const count = (v: View) => scoped().filter(VIEWS.find((x) => x.id === v)?.has ?? (() => false)).length;
  const title = (s: Session) => nameOf(s, items());
  const menu = useActionMenu<Session>((s) => actionsOf(s, title(s)));
  const folded = createMemo(() => retries(scoped()));
  const showAuto = () => param("auto") === "1";
  const autoCount = createMemo(() => scoped().filter(automatic).length);
  const list = createMemo(() => {
    const v = VIEWS.find((x) => x.id === view());
    const q = fold(query().trim());
    const { hidden } = folded();
    // The pilot's own sessions drown the person's: shown on asking, in a search, or while they work or wait.
    const keepAuto = showAuto() || !!q || view() === "running" || view() === "mine";
    const rows = scoped()
      .filter(
        (s) =>
          !hidden.has(s.id) &&
          (keepAuto || !automatic(s) || underWay(s) || s.state === "waiting") &&
          (!v || v.has(s)) &&
          (!account() || s.account === account()) &&
          (!q || fold(`${title(s)} ${projectName(s.project)} ${s.branch}`).includes(q)),
      )
      .sort((a, b) => rank(a) - rank(b) || moved(b) - moved(a));
    return byItem(rows);
  });
  /** The sessions per item in the list: an item of two or more gets a line of its own above them. */
  const perItem = createMemo(() => {
    const n = new Map<string, number>();
    for (const s of list()) {
      const key = itemKey(s);
      if (key) n.set(key, (n.get(key) ?? 0) + 1);
    }
    return n;
  });
  const grouped = (s: Session) => {
    const key = itemKey(s);
    return key !== null && (perItem().get(key) ?? 0) > 1;
  };
  /** The item of the session at `i` heads it when the line before is not of the same item. */
  const heads = (i: number) => {
    const s = list()[i] as Session;
    return grouped(s) && (i === 0 || itemKey(list()[i - 1] as Session) !== itemKey(s));
  };
  const itemOf = (s: Session) => {
    const id = itemOfTicket(s.ticket);
    return items().find((x) => x.id === id && x.project === s.project);
  };

  // Past two characters, the prompts and replies of the journal too, under the titles that match.
  const [hits, setHits] = createSignal<JournalHit[]>([]);
  const [moreHits, setMoreHits] = createSignal(false);
  let asked = 0;
  const search = async (q: string, from: number) => {
    const n = ++asked;
    const res = await http(`/api/history?${new URLSearchParams({ q, hits_from: String(from) })}`, undefined, {
      background: true,
    }).catch(() => null);
    if (n !== asked || !res?.ok) return;
    const found: History = await res.json();
    setHits(from ? [...hits(), ...found.hits] : found.hits);
    setMoreHits(found.hits.length === HITS);
  };
  createEffect(
    on(query, (q) => {
      const term = q.trim();
      asked++;
      if (term.length <= 2) {
        setHits([]);
        setMoreHits(false);
        return;
      }
      const timer = setTimeout(() => void search(term, 0), 250);
      onCleanup(() => clearTimeout(timer));
    }),
  );
  /** The sessions found in the conversations, those the titles already list aside. */
  const inConversations = createMemo(() => {
    const listed = new Set(list().map((s) => s.id));
    const v = VIEWS.find((x) => x.id === view());
    return hits().filter((h) => {
      const s = state.sessions.find((x) => x.id === h.session);
      return !listed.has(h.session) && (!s || ((!v || v.has(s)) && inScope(s.project)));
    });
  });
  const hitTitle = (h: JournalHit) => {
    const s = state.sessions.find((x) => x.id === h.session);
    return s ? title(s) : h.title || t("sessions.untitled_on", { date: plainDate(h.at) });
  };
  const openHit = (h: JournalHit) =>
    state.sessions.some((s) => s.id === h.session)
      ? setParam("s", h.session)
      : navigate(`/session?s=${h.session}`);

  const [shown, setShown] = createSignal(PAGE);
  let scroller: HTMLDivElement | undefined;
  let end: HTMLDivElement | undefined;
  createEffect(
    on([view, query, account], () => {
      setShown(PAGE);
      scroller?.scrollTo({ top: 0 });
    }),
  );
  onMount(() => {
    if (!end || typeof IntersectionObserver === "undefined") return setShown(Number.POSITIVE_INFINITY);
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && shown() < list().length) setShown(shown() + PAGE);
      },
      { root: scroller, rootMargin: "0px 0px 72px 0px" },
    );
    // Observed again once rows came in: the end may still be in reach, and only a change would say so.
    createEffect(
      on(shown, () => {
        if (!end) return;
        io.unobserve(end);
        io.observe(end);
      }),
    );
    onCleanup(() => io.disconnect());
  });

  /** Loading (its rows as placeholders), empty (one sentence, one action), or the list. */
  const phase = () =>
    loadState() === "loading"
      ? "loading"
      : simulated() === "empty" || (loadState() === "ready" && scoped().length === 0)
        ? "empty"
        : "list";

  /** Ctrl or Cmd + click picks a line, Shift + click the run from the last picked; Escape lets go. */
  const [picked, setPicked] = createSignal<ReadonlySet<string>>(new Set());
  let anchor: string | null = null;
  const onPickClick = (e: MouseEvent) => {
    if (!(e.ctrlKey || e.metaKey || e.shiftKey)) return;
    const el = (e.target as Element).closest<HTMLElement>(".ses-row[data-id]");
    const rows = list();
    const at = el ? rows.findIndex((s) => s.id === el.dataset.id) : -1;
    if (at < 0) return;
    e.preventDefault();
    e.stopPropagation();
    const id = (rows[at] as Session).id;
    const next = new Set(picked());
    const from = anchor ? rows.findIndex((s) => s.id === anchor) : -1;
    if (e.shiftKey && from >= 0)
      for (const s of rows.slice(Math.min(from, at), Math.max(from, at) + 1)) next.add(s.id);
    else if (!next.delete(id)) next.add(id);
    anchor = id;
    setPicked(next);
  };
  const onPickKey = (e: KeyboardEvent) => {
    if (e.key === "Escape" && picked().size > 0) setPicked(new Set<string>());
  };
  /** The menu of a picked line acts on the whole selection. */
  const menuActs = (s: Session) => {
    const group = picked().has(s.id) ? list().filter((x) => picked().has(x.id)) : [];
    return group.length > 1 ? groupActsOf(group, title) : actionsOf(s, title(s));
  };

  const pick = (v: View | "planned" | null) => setParam("filter", v === view() ? null : v);

  return (
    <main
      class="page pg-sessions"
      ref={(el) => el.addEventListener("click", onPickClick, true)}
      onKeyDown={onPickKey}
    >
      <PageHeader
        title={t("nav.sessions")}
        action={
          <a class="btn primary sm" href={href("/new")}>
            {t("nav.new_session")}
          </a>
        }
        bar={
          phase() !== "empty" && (
            <>
              <label class="ses-filter">
                <Icon name="search" />
                <input
                  id="sessions-filter"
                  name="q"
                  type="search"
                  placeholder={t("sessions.filter")}
                  aria-label={t("sessions.filter_label")}
                  value={query()}
                  onInput={(e) => setQuery(e.currentTarget.value)}
                  onChange={(e) => setParam("q", e.currentTarget.value.trim() || null)}
                />
              </label>
              <div class="seg" role="group" aria-label={t("sessions.state")}>
                <button type="button" aria-pressed={view() === null} onClick={() => pick(null)}>
                  {t("sessions.f.all")}
                  <Show when={phase() === "list"}>
                    <span class="n">{scoped().length}</span>
                  </Show>
                </button>
                <For each={VIEWS}>
                  {(v) => (
                    <button type="button" aria-pressed={view() === v.id} onClick={() => pick(v.id)}>
                      {t(v.label)}
                      <Show when={phase() === "list"}>
                        <span class="n">{count(v.id)}</span>
                      </Show>
                    </button>
                  )}
                </For>
                <Show when={autoCount() > 0}>
                  <button
                    type="button"
                    aria-pressed={showAuto()}
                    title={t("sessions.f.auto_title")}
                    onClick={() => setParam("auto", showAuto() ? null : "1")}
                  >
                    {t("sessions.f.auto")}
                    <Show when={phase() === "list"}>
                      <span class="n">{autoCount()}</span>
                    </Show>
                  </button>
                </Show>
                <Show when={state.routines.length > 0}>
                  <button type="button" aria-pressed={view() === "planned"} onClick={() => pick("planned")}>
                    {t("plan.filter")}
                  </button>
                </Show>
              </div>
              <span class="grow" />
              <Show when={state.accounts.length > 1}>
                <select
                  id="sessions-account"
                  name="account"
                  class="select"
                  aria-label={t("sessions.account")}
                  value={account()}
                  onChange={(e) => setAccount(e.currentTarget.value)}
                >
                  <option value="">{t("sessions.all_accounts")}</option>
                  <For each={state.accounts}>{(a) => <option value={a.id}>{a.name}</option>}</For>
                </select>
              </Show>
              <Show when={phase() === "list"}>
                <Places />
              </Show>
            </>
          )
        }
      />
      <Show when={items.failed()}>
        <ErrorCard what={t("doing.items_what")} retry={items.retry} />
      </Show>
      <div class="ses-list" ref={scroller} aria-busy={phase() === "loading"}>
        <Show
          when={phase() !== "empty"}
          fallback={
            <Empty
              icon="chat"
              text={t("sessions.none")}
              action={{ label: t("nav.new_session"), run: () => navigate("/new") }}
            />
          }
        >
          <Show when={phase() === "list"} fallback={<Placeholders />}>
            <Show when={view() !== "planned"} fallback={<RoutineList />}>
              <For each={list().slice(0, shown())}>
                {(s, i) => (
                  <>
                    <Show when={heads(i())}>
                      <a
                        class="ses-item"
                        href={href(
                          `/work?item=${encodeURIComponent(itemOfTicket(s.ticket) ?? "")}`,
                          s.project,
                        )}
                        title={t("sessions.item_open")}
                      >
                        <Icon name="kanban" />
                        <span class="ses-item-t">{plainText(itemOf(s)?.title ?? title(s))}</span>
                        <span class="n">{perItem().get(itemKey(s) ?? "")}</span>
                      </a>
                    </Show>
                    <Line
                      s={s}
                      sub={grouped(s)}
                      title={
                        grouped(s) && itemOf(s)
                          ? underItem(s, title(s), plainText(itemOf(s)?.title ?? ""))
                          : title(s)
                      }
                      retried={folded().count.get(s.id)}
                      selected={param("s") === s.id}
                      picked={picked().has(s.id)}
                      menu={menu.on(s)}
                      onMore={(el) => menu.openAt(s, el)}
                    />
                    <Show when={view() === "running"}>
                      <Tasks session={s} />
                    </Show>
                  </>
                )}
              </For>
              <Show when={list().length === 0 && inConversations().length === 0 && state.sessions.length > 0}>
                <p class="ses-none">
                  {view() === "running" && !query() ? t("sessions.run_none") : t("sessions.no_match")}
                </p>
              </Show>
              <Show when={inConversations().length > 0}>
                <div class="label ses-hits">
                  {t("sessions.in_conversations")} <span class="n">{inConversations().length}</span>
                </div>
                <For each={inConversations()}>
                  {(h) => (
                    <button type="button" class="ses-hit" onClick={() => openHit(h)}>
                      <span class="ses-hit-head">
                        <b>{hitTitle(h)}</b>
                        <span>
                          {t(h.kind === "reply" ? "hit.reply" : "hit.prompt")} ·{" "}
                          {t("hit.turn", { n: h.turn })} · {when(h.at)}
                        </span>
                      </span>
                      <span class="ses-hit-snip">
                        <Mark text={h.text} needle={query()} />
                      </span>
                    </button>
                  )}
                </For>
                <Show when={moreHits()}>
                  <button
                    type="button"
                    class="btn sm ghost ses-more"
                    onClick={() => void search(query().trim(), hits().length)}
                  >
                    {t("sessions.more_hits")}
                  </button>
                </Show>
              </Show>
            </Show>
          </Show>
        </Show>
        <div ref={end} />
      </div>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={menuActs(m().of)} close={menu.close} />}
      </Show>
      <TipOfDay place="sessions" />
    </main>
  );
}

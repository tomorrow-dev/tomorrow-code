import { createEffect, createMemo, createSignal, For, Index, on, onCleanup, onMount, Show } from "solid-js";
import { loadState, send, simulated, state } from "../../data";
import { useItems } from "../../doing/items";
import { sessionTitle } from "../../doing/rules";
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
import { Empty } from "../../ui/Empty";
import { ErrorCard } from "../../ui/ErrorCard";
import { Mark } from "../../ui/Mark";
import { PageHeader } from "../../ui/PageHeader";
import { Panel } from "../../ui/Panel";
import { Row } from "../../ui/Row";
import { Skeleton } from "../../ui/Skeleton";
import { TipOfDay } from "../../ui/TipOfDay";
import { RoutineList } from "../shared/Routines";
import { Preview } from "./Preview";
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

/** What the pilot glues to the title of a session it starts for a goal. */
const OBJECTIVE = /\s*\(objective: [^)]*\)\s*$/;

/** The title of a line, never « untitled »: its own (else its first prompt, from the daemon), its item's, else the day it started. */
function nameOf(s: Session, items: { id: string; project: string; title: string }[]) {
  const name = sessionTitle(s, items, "").replace(OBJECTIVE, "").trim();
  return (
    name.replace(/`|\*\*/g, "") ||
    t("sessions.untitled_on", { date: plainDate(s.started_at || Date.now() / 1000) })
  );
}

type Act = { id: string; label: string; run: () => void; href?: string };

/** What can be done on a session: open it, resume or retry it, stop it while it works. */
function actionsOf(s: Session, name: string): Act[] {
  const page = `/session?s=${s.id}`;
  const open = () => navigate(page);
  const act = (cmd: Command, message: string, undo?: Command) => {
    void send(cmd);
    toast(message, { undo: undo ? () => void send(undo) : undefined });
  };
  const out: Act[] = [{ id: "open", label: t("sessions.a.open"), run: open, href: href(page) }];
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
  return out;
}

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

function Line(props: { s: Session; title: string; selected: boolean; onMenu: (e: MouseEvent) => void }) {
  const s = () => props.s;
  const p = () => state.projects.find((x) => x.id === s().project);
  const label = () => t(`sessions.s.${s().state}` as Key);
  return (
    <div class="ses-row" data-id={s().id} onContextMenu={(e) => props.onMenu(e)}>
      <Row
        title={props.title}
        status={<span class={`st ${ST[s().state]}`} role="img" aria-label={label()} title={label()} />}
        project={
          <>
            <span class={`pdot p${p()?.color ?? 0}`} />
            {projectName(s().project)}
          </>
        }
        meta={<span title={last(s()) ? fullDate(last(s())) : undefined}>{when(last(s()))}</span>}
        onOpen={() => setParam("s", s().id)}
        selected={props.selected}
        actions={
          <For each={actionsOf(s(), props.title)}>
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

/** The menu of a line, where the right click was. */
function Menu(props: { at: { x: number; y: number }; acts: Act[]; close: () => void }) {
  let box: HTMLDivElement | undefined;
  const away = (e: Event) => {
    if (!box?.contains(e.target as Node)) props.close();
  };
  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      props.close();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const items = [...(box?.querySelectorAll("button") ?? [])];
      const i = items.indexOf(document.activeElement as HTMLButtonElement);
      items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    }
  };
  onMount(() => {
    box?.querySelector("button")?.focus();
    document.addEventListener("pointerdown", away, true);
    document.addEventListener("keydown", key, true);
    window.addEventListener("blur", props.close);
    window.addEventListener("resize", props.close);
    document.addEventListener("scroll", props.close, true);
  });
  onCleanup(() => {
    document.removeEventListener("pointerdown", away, true);
    document.removeEventListener("keydown", key, true);
    window.removeEventListener("blur", props.close);
    window.removeEventListener("resize", props.close);
    document.removeEventListener("scroll", props.close, true);
  });
  return (
    <div
      ref={box}
      class="ses-menu"
      role="menu"
      style={{
        left: `${Math.min(props.at.x, innerWidth - 216)}px`,
        top: `${Math.min(props.at.y, innerHeight - 8 - props.acts.length * 32)}px`,
      }}
    >
      <For each={props.acts}>
        {(a) => (
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              props.close();
              a.run();
            }}
          >
            {a.label}
          </button>
        )}
      </For>
    </div>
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
  const opened = () => state.sessions.find((s) => s.id === param("s"));
  const [menu, setMenu] = createSignal<{ s: Session; x: number; y: number } | null>(null);
  const openMenu = (s: Session, e: MouseEvent) => {
    e.preventDefault();
    // From the keyboard (menu key, Shift+F10) the event has no place: the menu opens under the line.
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    setMenu({ s, x: e.clientX || r.left + 48, y: e.clientY || r.bottom });
  };
  const list = createMemo(() => {
    const v = VIEWS.find((x) => x.id === view());
    const q = fold(query().trim());
    return scoped()
      .filter(
        (s) =>
          (!v || v.has(s)) &&
          (!account() || s.account === account()) &&
          (!q || fold(`${title(s)} ${projectName(s.project)} ${s.branch}`).includes(q)),
      )
      .sort((a, b) => rank(a) - rank(b) || moved(b) - moved(a));
  });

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

  const pick = (v: View | "planned" | null) => setParam("filter", v === view() ? null : v);

  return (
    <main class="page pg-sessions">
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
                {(s) => (
                  <>
                    <Line
                      s={s}
                      title={title(s)}
                      selected={param("s") === s.id}
                      onMenu={(e) => openMenu(s, e)}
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
      <Panel
        open={!!opened()}
        onClose={() => setParam("s", null)}
        title={opened() ? title(opened() as Session) : ""}
        status={<Show when={opened()}>{(o) => <span class={`st ${ST[o().state]}`} />}</Show>}
        onExpand={() => navigate(`/session?s=${param("s")}`)}
      >
        <Show when={opened()}>
          {(o) => (
            <>
              <div class="ses-acts">
                {/* By place: a session that moves keeps its buttons, and the focus on them. */}
                <Index each={actionsOf(o(), title(o()))}>
                  {(a, i) => (
                    <button
                      class={i === 0 ? "btn primary sm" : "btn sm"}
                      type="button"
                      onClick={() => a().run()}
                    >
                      {a().label}
                    </button>
                  )}
                </Index>
              </div>
              <Preview s={o()} />
            </>
          )}
        </Show>
      </Panel>
      <Show when={menu()}>
        {(m) => <Menu at={m()} acts={actionsOf(m().s, title(m().s))} close={() => setMenu(null)} />}
      </Show>
      <TipOfDay place="sessions" />
    </main>
  );
}

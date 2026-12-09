import {
  createEffect,
  createMemo,
  createSignal,
  For,
  lazy,
  onCleanup,
  onMount,
  Show,
  Suspense,
} from "solid-js";
import { act } from "../../activity/store";
import { refusal, refusalAll, send, state } from "../../data";
import { projectName } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Command } from "../../gen/Command";
import type { ProposedSkill } from "../../gen/ProposedSkill";
import { type Key, t } from "../../i18n";
import { createResource } from "../../resource";
import { navigate, param, project } from "../../router";
import { inScope } from "../../shell/scope";
import { toast } from "../../ui";
import { Badge } from "../../ui/Badge";
import { ErrorCard } from "../../ui/ErrorCard";
import { Progress } from "../../ui/Progress";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import { EmptyBig } from "../shared/EmptyBig";
import { backlogStamp, bumpBacklog, loadBacklog } from "./backlog";
import { parseFilter, type Row } from "./filter";
import { covered, duplicates, handled, type KeyAction, keyAction, STATE_OF, typing, workAsked } from "./keys";
import { merge } from "./merge";
import { asView, COLUMNS, type Column, column, decisions, RECENT_S, VIEWS, type View } from "./work";
import "./backlog.css";

const Timeline = lazy(() => import("./Timeline"));
const Advanced = lazy(() => import("./Advanced"));

const MOVE_PX = 5;
const EDGE_PX = 40;
const SHOWN_DECISIONS = 2;
const VIEW_KEY = "tmrw.work.view";
const SHOTS = [
  { id: "before", label: "kb.before" },
  { id: "after", label: "kb.after" },
] as const;

const phone = window.matchMedia("(max-width: 720px)");
const [compact, setCompact] = createSignal(phone.matches);
phone.addEventListener("change", (e) => setCompact(e.matches));

interface Drag {
  id: string;
  x: number;
  y: number;
  width: number;
  /** Where the pointer holds the card. */
  dx: number;
  dy: number;
}
interface Over {
  col: string;
  /** The card the dragged one lands before; none: at the end. */
  before: string | null;
}

/** The state of an item in the words of every day: only what is not obvious from its column. */
function Pill(props: { status: BacklogStatus }) {
  return (
    <>
      <Show when={props.status === "doing"}>
        <Badge status="run" />
      </Show>
      <Show when={props.status === "blocked"}>
        <span class="sbadge block">{t("wk.blocked")}</span>
      </Show>
      <Show when={props.status === "test"}>
        <span class="sbadge you">{t("wk.yours")}</span>
      </Show>
    </>
  );
}

function Card(props: {
  item: BacklogItem;
  milestone?: string;
  row?: boolean;
  dragging?: boolean;
  marked?: boolean;
  current?: boolean;
  picked?: boolean;
  open?: (item: BacklogItem) => void;
  onUndo?: (item: BacklogItem) => void;
}) {
  const item = () => props.item;
  const proven = () => item().criteria.filter((c) => c.proof !== null).length;
  return (
    <div
      class="kb-card"
      classList={{
        dragging: props.dragging,
        marked: props.marked,
        row: props.row,
        done: item().status === "done",
        current: props.current,
        picked: props.picked,
      }}
      data-id={item().id}
      aria-current={props.current ? "true" : undefined}
      data-content
    >
      <span class="grip" role="img" aria-label={t("kb.grip", { title: item().title })} />
      <button
        class="kb-title"
        type="button"
        aria-label={t("wk.open", { title: item().title })}
        onClick={() => props.open?.(item())}
      >
        {item().title}
      </button>
      <div class="kb-meta">
        <Pill status={item().status} />
        <span class="muted">{item().assignee === "agent" ? t("kb.agent") : t("kb.you")}</span>
        <Show when={props.milestone}>
          <span class="kb-ms">{props.milestone}</span>
        </Show>
        <Show when={!project()}>
          <span class="kb-proj muted">
            <span class={`pdot p${state.projects.find((p) => p.id === item().project)?.color ?? 0}`} />
            {projectName(item().project)}
          </span>
        </Show>
      </div>
      <Show when={!props.row && item().status === "done" && item().links.some((l) => l.kind === "pr")}>
        <button class="btn sm ghost" type="button" onClick={() => void props.onUndo?.(item())}>
          {t("kb.undo_delivery")}
        </button>
      </Show>
      <Show when={!props.row && item().criteria.length > 0}>
        <Progress
          pct={(proven() / item().criteria.length) * 100}
          status={proven() === item().criteria.length ? "done" : "run"}
          label={`${t("kb.criteria")} ${t("kb.proven", { done: proven(), total: item().criteria.length })}`}
        />
      </Show>
    </div>
  );
}

/** The detail of an item, in a side panel: its state in one choice, and what it delivered. */
function Panel(props: { item: BacklogItem; close: () => void; changed: () => void }) {
  const item = () => props.item;
  const [title, setTitle] = createSignal(props.item.title);
  const save = (status: BacklogStatus) => {
    const was = item();
    const cmds: Command[] = [];
    if (status !== was.status) cmds.push({ cmd: "backlog_set_status", id: was.id, status });
    if (title().trim() && title().trim() !== was.title)
      cmds.push({ cmd: "backlog_rename", id: was.id, title: title().trim() });
    props.close();
    void act({
      label: t("tell.saved"),
      target: `item:${was.id}`,
      run: async () => {
        const reason = await refusalAll(cmds);
        props.changed();
        return reason;
      },
      undo: async () => {
        await refusalAll([
          { cmd: "backlog_rename", id: was.id, title: was.title },
          { cmd: "backlog_set_status", id: was.id, status: was.status },
        ]);
        props.changed();
      },
    });
  };
  const [status, setStatus] = createSignal<BacklogStatus>(props.item.status);
  return (
    <div class="scrim" onClick={props.close}>
      <form
        class="wk-panel"
        role="dialog"
        aria-modal="true"
        aria-label={item().title}
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          void save(status());
        }}
      >
        <label class="field">
          <span>{t("tell.title")}</span>
          <input class="input" type="text" value={title()} onInput={(e) => setTitle(e.currentTarget.value)} />
        </label>
        <label class="field">
          <span>{t("wk.state")}</span>
          <select
            class="input"
            value={status()}
            onChange={(e) => setStatus(e.currentTarget.value as BacklogStatus)}
          >
            <For each={["todo", "doing", "blocked", "test", "done"] as const}>
              {(s) => <option value={s}>{t(`tell.st_${s}` as Key)}</option>}
            </For>
          </select>
        </label>
        <Show when={item().proof}>
          {(proof) => (
            <section class="kb-proof">
              <Show when={proof().summary}>
                <p>{proof().summary}</p>
              </Show>
              <Show when={proof().link}>
                {(link) => (
                  <a class="kb-link" href={link()} target="_blank" rel="noreferrer">
                    {t("kb.test")}
                  </a>
                )}
              </Show>
              <div class="kb-shots">
                <For each={SHOTS.filter((s) => proof()[s.id])}>
                  {(shot) => (
                    <figure>
                      <img
                        loading="lazy"
                        alt={t(shot.label)}
                        src={`/api/backlog/proof?p=${encodeURIComponent(item().project)}&id=${encodeURIComponent(item().id)}&shot=${shot.id}`}
                      />
                      <figcaption class="muted">{t(shot.label)}</figcaption>
                    </figure>
                  )}
                </For>
              </div>
            </section>
          )}
        </Show>
        <Show when={item().links.find((l) => l.kind === "preview")}>
          {(l) => (
            <a class="kb-link" href={l().url} target="_blank" rel="noreferrer">
              {t("kb.preview")}
            </a>
          )}
        </Show>
        <div class="tell-actions">
          <button class="btn sm" type="button" onClick={props.close}>
            {t("wk.close")}
          </button>
          <button class="btn sm primary" type="submit">
            {t("tell.save")}
          </button>
        </div>
      </form>
    </div>
  );
}

/** First opening of a project: its plan proposed from the repository, the goal being the only question. */
function Propose(props: { target: string; done: () => void }) {
  const [goal, setGoal] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const run = async () => {
    setBusy(true);
    const why = await refusal({ cmd: "propose_roadmap", project: props.target, goal: goal().trim() || null });
    setBusy(false);
    if (why === null) {
      toast(t("rm.proposed"));
      props.done();
    }
  };
  return (
    <form
      class="card empty-big rm-propose"
      data-content
      onSubmit={(e) => {
        e.preventDefault();
        void run();
      }}
    >
      <b>{t("kb.none")}</b>
      <p>{t("rm.propose_hint")}</p>
      <label>
        <span class="muted">{t("rm.goal")}</span>
        <input type="text" value={goal()} onInput={(e) => setGoal(e.currentTarget.value)} />
      </label>
      <button class="btn sm primary" type="submit" disabled={busy()}>
        {t("rm.propose")}
      </button>
    </form>
  );
}

function Skeletons() {
  return (
    <div class="kb-board" aria-busy="true">
      <SkeletonWord />
      <For each={COLUMNS}>
        {() => (
          <section class="kb-col">
            <div class="kb-head">
              <Skeleton width="40%" />
            </div>
            <For each={[0, 1]}>{() => <Skeleton height="64px" />}</For>
          </section>
        )}
      </For>
    </div>
  );
}

export default function Travail() {
  const [data, { refetch }] = createResource(() => ({ p: project(), v: backlogStamp() }), loadBacklog, {
    initialValue: null,
  });
  const [items, setItems] = createSignal<BacklogItem[]>([]);
  createEffect(() => {
    const d = data();
    if (d && d !== "error") setItems(d.items.filter((i) => inScope(i.project)));
  });
  const milestones = createMemo(() => {
    const d = data();
    return d && d !== "error" ? d.milestones.filter((m) => inScope(m.project)) : [];
  });
  const milestoneOf = (i: BacklogItem) =>
    milestones().find((m) => m.id === i.milestone && m.project === i.project)?.title;

  const view = (): View =>
    asView(param("v")) ?? asView(localStorage.getItem(VIEW_KEY)) ?? (compact() ? "list" : "board");
  const setView = (v: View) => {
    localStorage.setItem(VIEW_KEY, v);
    navigate(`/travail?v=${v}`, { replace: true });
  };
  const [filter, setFilter] = createSignal("");
  const [advanced, setAdvanced] = createSignal(false);
  const [group, setGroup] = createSignal<"state" | "milestone">("state");
  const [critical, setCritical] = createSignal(false);
  const [adding, setAdding] = createSignal(false);
  const [draft, setDraft] = createSignal("");
  const [allDecisions, setAllDecisions] = createSignal(false);
  const [allDone, setAllDone] = createSignal(false);
  const [opened, setOpened] = createSignal<BacklogItem | null>(null);
  createEffect(() => {
    const id = param("item");
    const found = id ? items().find((i) => i.id === id) : undefined;
    if (found) setOpened(found);
  });

  const shown = createMemo(() => {
    const keep = parseFilter(filter());
    return items().filter(
      (i) => i.status !== "proposed" && keep({ item: i, milestone: milestoneOf(i) ?? "" } satisfies Row),
    );
  });
  const waiting = createMemo(() => decisions(items()));
  const askedNow = () => waiting().slice(0, allDecisions() ? undefined : SHOWN_DECISIONS);
  const recent = (i: BacklogItem) => allDone() || Date.now() / 1000 - i.updated_at < RECENT_S;
  const cards = (col: Column) =>
    col.statuses.flatMap((s) => shown().filter((i) => i.status === s && (col.id !== "done" || recent(i))));
  const hiddenDone = () =>
    shown().filter((i) => i.status === "done").length - cards(COLUMNS[2] as Column).length;
  const lanes = createMemo(() => {
    if (group() !== "milestone") return [{ key: "", title: "", items: shown() }];
    const ids = [...new Set(shown().map((i) => `${i.project}/${i.milestone ?? ""}`))];
    return ids.map((id) => {
      const list = shown().filter((i) => `${i.project}/${i.milestone ?? ""}` === id);
      return { key: id, title: list[0] ? (milestoneOf(list[0]) ?? "") : "", items: list };
    });
  });

  const [current, setCurrent] = createSignal<string | null>(null);
  const [picked, setPicked] = createSignal<Set<string>>(new Set<string>());
  const [heard, setHeard] = createSignal("");
  let filterBox: HTMLInputElement | undefined;

  const [drag, setDrag] = createSignal<Drag | null>(null);
  const [over, setOver] = createSignal<Over | null>(null);
  let board: HTMLDivElement | undefined;

  /** Where the pointer is over the work: the column and the card it would land before. */
  const hit = (x: number, y: number, id: string): Over | null => {
    const col = document.elementFromPoint(x, y)?.closest<HTMLElement>(".kb-col");
    if (!col?.dataset.col) return null;
    const near = [...col.querySelectorAll<HTMLElement>(".kb-card[data-id]")].filter(
      (c) => c.dataset.id !== id,
    );
    const next = near.find((c) => {
      const r = c.getBoundingClientRect();
      return y < r.top + r.height / 2;
    });
    return { col: col.dataset.col, before: next?.dataset.id ?? null };
  };

  const place = async (item: BacklogItem, to: Over) => {
    const before = items();
    const target = COLUMNS.find((c) => c.id === to.col) as Column;
    const status = column(item.status) === target ? item.status : (target.statuses[0] as BacklogStatus);
    const list = cards(target).filter((i) => i.id !== item.id);
    const at = to.before === null ? list.length : list.findIndex((i) => i.id === to.before);
    if (status === item.status && at === cards(target).findIndex((i) => i.id === item.id)) return;
    const mine = (i: BacklogItem) => i.project === item.project;
    /** The neighbour of the same project the move names: the one it goes before, else the one it goes after. */
    const named = (prev?: BacklogItem, next?: BacklogItem) => ({
      before: next?.id ?? null,
      after: next ? null : (prev?.id ?? null),
    });
    const next = list.slice(at).find(mine);
    const prev = list.slice(0, at).reverse().find(mine);
    const own = before.filter(mine);
    const was = own.findIndex((i) => i.id === item.id);
    const back = named(own[was - 1], own[was + 1]);
    const where = named(prev, next);
    const out = before.filter((i) => i.id !== item.id);
    const anchor = out.findIndex((i) => i.id === (next ?? prev)?.id);
    out.splice(anchor < 0 ? before.indexOf(item) : anchor + (next ? 0 : 1), 0, { ...item, status });
    setItems(out);

    const sync = async (
      st: BacklogStatus,
      changed: boolean,
      dest: { before: string | null; after: string | null },
    ) => {
      const cmds: Command[] = [];
      if (changed) cmds.push({ cmd: "backlog_set_status", id: item.id, status: st });
      if (dest.before || dest.after) cmds.push({ cmd: "backlog_move", id: item.id, ...dest });
      const reason = await refusalAll(cmds);
      await refetch();
      return reason;
    };
    void act({
      label:
        status === item.status
          ? t("kb.reordered", { title: item.title })
          : t("kb.moved", { title: item.title, col: t(target.label) }),
      target: `item:${item.id}`,
      key: "kanban",
      apply: () => {
        setItems(out);
        return () => setItems(before);
      },
      run: () => sync(status, status !== item.status, where),
      undo: async () => void (await sync(item.status, status !== item.status, back)),
    });
  };

  const skills = () => {
    const d = data();
    return d && d !== "error" ? d.skills.filter((s) => inScope(s.project)) : [];
  };
  const decideSkill = async (skill: ProposedSkill, keep: boolean) => {
    await act({
      label: t(keep ? "kb.kept" : "kb.discarded", { name: skill.name }),
      target: `skill:${skill.name}`,
      run: () =>
        refusalAll([
          { cmd: keep ? "keep_skill" : "discard_skill", project: skill.project, name: skill.name },
        ]),
    });
    await refetch();
  };

  /** The three answers to a proposal; each is one tap and can be undone. */
  const answer = async (item: BacklogItem, verdict: "yes" | "later" | "no") => {
    const own = items().filter((i) => i.project === item.project && i.id !== item.id);
    const last = own[own.length - 1];
    const cmds: Command[] =
      verdict === "no"
        ? [{ cmd: "backlog_remove", id: item.id }]
        : [
            ...(item.status === "proposed"
              ? [{ cmd: "backlog_set_status" as const, id: item.id, status: "todo" as const }]
              : []),
            ...(verdict === "later" && last
              ? [{ cmd: "backlog_move" as const, id: item.id, before: null, after: last.id }]
              : []),
          ];
    const back: Command =
      verdict === "no"
        ? { cmd: "backlog_restore", project: item.project, id: item.id }
        : { cmd: "backlog_set_status", id: item.id, status: item.status };
    await act({
      label: t(verdict === "yes" ? "wk.accepted" : verdict === "later" ? "wk.postponed" : "wk.rejected", {
        title: item.title,
      }),
      target: `item:${item.id}`,
      run: async () => {
        const reason = await refusalAll(cmds);
        bumpBacklog();
        return reason;
      },
      undo: async () => {
        await refusalAll([back]);
        bumpBacklog();
      },
    });
  };

  const undoDelivery = async (item: BacklogItem) => {
    if (await send({ cmd: "backlog_undo", id: item.id })) toast(t("kb.undone"));
    await refetch();
  };

  const target = () =>
    project() ||
    (state.projects.length === 1
      ? (state.projects[0]?.id ?? "")
      : (items()[0]?.project ?? state.projects[0]?.id ?? ""));
  const add = async (e: Event) => {
    e.preventDefault();
    const title = draft().trim();
    if (!title || !target()) return;
    setDraft("");
    setAdding(false);
    if (await send({ cmd: "backlog_create", project: target(), title, milestone: null })) {
      toast(t("tell.created", { what: title }));
      bumpBacklog();
    }
  };

  /** What the keys walk through, in the order of the screen: the decisions, then each column. */
  const order = (): BacklogItem[] =>
    view() === "timeline" ? [] : [...askedNow(), ...COLUMNS.flatMap((c) => cards(c))];
  const currentItem = () => order().find((i) => i.id === current()) ?? null;
  /** The items a gesture applies to: the selected ones, else the current one. */
  const targets = () => {
    const chosen = order().filter((i) => picked().has(i.id));
    const one = currentItem();
    return chosen.length > 0 ? chosen : one ? [one] : [];
  };
  const select = (item: BacklogItem | undefined) => {
    setCurrent(item?.id ?? null);
    if (!item) return;
    const col = column(item.status);
    const list = col ? cards(col) : askedNow();
    setHeard(
      t("kb.current", {
        title: item.title,
        col: t(col?.label ?? "kb.proposed"),
        at: list.findIndex((i) => i.id === item.id) + 1,
        total: list.length,
      }),
    );
    queueMicrotask(() =>
      document.querySelector(`[data-id="${CSS.escape(item.id)}"]`)?.scrollIntoView({ block: "nearest" }),
    );
  };
  const step = (by: number) => {
    const all = order();
    if (all.length === 0) return;
    const at = all.findIndex((i) => i.id === current());
    select(all[at < 0 ? (by > 0 ? 0 : all.length - 1) : Math.min(Math.max(at + by, 0), all.length - 1)]);
  };
  /** Left and right: the item at the same height in the neighbouring column. */
  const sideways = (by: number) => {
    const item = currentItem();
    if (!item) return step(1);
    const from = COLUMNS.findIndex((c) => c === column(item.status));
    for (let c = from + by; c >= 0 && c < COLUMNS.length; c += by) {
      const list = cards(COLUMNS[c] as Column);
      if (list.length === 0) continue;
      const own = from < 0 ? 0 : cards(COLUMNS[from] as Column).findIndex((i) => i.id === item.id);
      return select(list[Math.min(Math.max(own, 0), list.length - 1)]);
    }
  };
  /** Shift J and K: one place down or up in the order of the column. */
  const rank = (item: BacklogItem, by: 1 | -1) => {
    const col = column(item.status);
    if (!col) return;
    const list = cards(col);
    const at = list.findIndex((i) => i.id === item.id);
    if (at + by < 0 || at + by >= list.length) return;
    void place(item, { col: col.id, before: (by > 0 ? list[at + 2] : list[at - 1])?.id ?? null });
  };
  const run = (action: KeyAction) => {
    const [first] = targets();
    switch (action) {
      case "next":
        return step(1);
      case "prev":
        return step(-1);
      case "left":
        return sideways(-1);
      case "right":
        return sideways(1);
      case "create":
        return setAdding(true);
      case "filter":
        return filterBox?.focus();
      case "view": {
        const at = VIEWS.findIndex((v) => v.id === view());
        return setView((VIEWS[(at + 1) % VIEWS.length] as { id: View }).id);
      }
      case "open":
      case "edit":
        return first ? setOpened(first) : undefined;
      case "mark": {
        const item = currentItem();
        if (!item) return;
        const next = new Set(picked());
        if (!next.delete(item.id)) next.add(item.id);
        setPicked(next);
        return setHeard(t("kb.marked", { n: next.size }));
      }
      case "clear":
        setPicked(new Set<string>());
        return setCurrent(null);
      case "down":
      case "up":
        return first ? rank(first, action === "down" ? 1 : -1) : undefined;
      case "accept":
      case "later":
      case "reject":
        for (const item of targets())
          if (item.status === "proposed")
            void answer(item, action === "accept" ? "yes" : action === "later" ? "later" : "no");
        return;
      case "merge": {
        const item = targets().find((i) => i.status === "proposed");
        const twin = item ? duplicates(item, items())[0] : undefined;
        if (!item || !twin) return void toast(t("triage.no_twin"));
        return void merge(item, twin);
      }
      default: {
        const status = STATE_OF[action];
        const col = status ? column(status) : undefined;
        if (!status || !col) return;
        for (const item of targets())
          if (item.status !== status) void place(item, { col: col.id, before: null });
      }
    }
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || typing(e.target) || covered()) return;
    const action = keyAction(e);
    if (!action) return;
    // Enter on a button or a link is theirs; Escape with nothing chosen is the shell's.
    if (action === "open" && (e.target as Element).closest("button, a, summary")) return;
    if (action === "clear" && !current() && picked().size === 0) return;
    e.preventDefault();
    run(action);
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));
  /** What the palette asks, once each, even when it asked before the page was there. */
  createEffect(() => {
    const asked = workAsked();
    if (!asked || asked.n <= handled.n) return;
    handled.n = asked.n;
    run(asked.action);
  });

  let stop: (() => void) | undefined;
  onCleanup(() => stop?.());
  const onPointerDown = (e: PointerEvent) => {
    const el = (e.target as Element).closest<HTMLElement>(".kb-card[data-id]");
    if (!el || e.button !== 0) return;
    if (e.pointerType === "touch" && !(e.target as Element).closest(".grip")) return;
    if ((e.target as Element).closest("button, a")) return;
    const item = items().find((i) => i.id === el.dataset.id);
    if (!item) return;
    const box = el.getBoundingClientRect();
    const sx = e.clientX;
    const sy = e.clientY;
    let started = false;
    const move = (m: PointerEvent) => {
      if (!started) {
        if (Math.hypot(m.clientX - sx, m.clientY - sy) < MOVE_PX) return;
        started = true;
        document.body.classList.add("kb-dragging");
      }
      setDrag({
        id: item.id,
        x: m.clientX,
        y: m.clientY,
        width: box.width,
        dx: sx - box.left,
        dy: sy - box.top,
      });
      setOver(hit(m.clientX, m.clientY, item.id));
      if (board) {
        const r = board.getBoundingClientRect();
        if (m.clientX < r.left + EDGE_PX) board.scrollLeft -= 14;
        else if (m.clientX > r.right - EDGE_PX) board.scrollLeft += 14;
      }
    };
    const end = (u: PointerEvent) => {
      const to = started && u.type === "pointerup" ? hit(u.clientX, u.clientY, item.id) : null;
      stop?.();
      if (to) void place(item, to);
    };
    stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      document.body.classList.remove("kb-dragging");
      setDrag(null);
      setOver(null);
      stop = undefined;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  };

  const columns = (list: BacklogItem[], row: boolean) => (
    <For each={COLUMNS}>
      {(col) => {
        const mine = () => cards(col).filter((i) => list.includes(i));
        return (
          <section
            class="kb-col"
            data-col={col.id}
            classList={{ target: over()?.col === col.id, folded: row && col.id === "done" && !allDone() }}
            aria-label={t(col.label)}
          >
            <div class="kb-head">
              <b>{t(col.label)}</b>
              <span class="muted">{mine().length}</span>
            </div>
            <For each={mine()}>
              {(item) => (
                <Card
                  item={item}
                  row={row}
                  milestone={row ? milestoneOf(item) : undefined}
                  dragging={drag()?.id === item.id}
                  marked={over()?.col === col.id && over()?.before === item.id}
                  current={current() === item.id}
                  picked={picked().has(item.id)}
                  open={setOpened}
                  onUndo={undoDelivery}
                />
              )}
            </For>
            <Show when={mine().length === 0}>
              <div class="kb-empty muted">{t("kb.empty_col")}</div>
            </Show>
            <Show when={col.id === "done" && hiddenDone() > 0 && !allDone()}>
              <button class="btn sm ghost" type="button" onClick={() => setAllDone(true)}>
                {t("wk.show_done", { n: hiddenDone() })}
              </button>
            </Show>
            <div class="kb-end" classList={{ marked: over()?.col === col.id && over()?.before === null }} />
          </section>
        );
      }}
    </For>
  );

  return (
    <main class="page pg-backlog wk">
      <p class="sr" role="status" aria-live="polite">
        {heard()}
      </p>
      <header class="wk-bar">
        <select
          class="input wk-pick"
          aria-label={t("wk.view")}
          value={view()}
          onChange={(e) => setView(e.currentTarget.value as View)}
        >
          <For each={VIEWS}>{(v) => <option value={v.id}>{t(v.label)}</option>}</For>
        </select>
        <div class="seg wk-tabs" role="tablist" aria-label={t("wk.view")}>
          <For each={VIEWS}>
            {(v) => (
              <button type="button" role="tab" aria-selected={view() === v.id} onClick={() => setView(v.id)}>
                {t(v.label)}
              </button>
            )}
          </For>
        </div>
        <input
          class="input wk-filter"
          type="search"
          placeholder={t("wk.filter")}
          aria-label={t("wk.filter")}
          ref={filterBox}
          aria-keyshortcuts="/"
          value={filter()}
          onInput={(e) => setFilter(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Escape" && e.currentTarget.blur()}
        />
        <button
          class="btn sm ghost wk-adv"
          type="button"
          aria-expanded={advanced()}
          onClick={() => setAdvanced((a) => !a)}
        >
          {t("wk.advanced")}
        </button>
        <button class="btn sm primary wk-add" type="button" onClick={() => setAdding((a) => !a)}>
          <span aria-hidden="true">+</span> {t("wk.add")}
        </button>
      </header>
      <Show when={adding()}>
        <form class="wk-new" onSubmit={(e) => void add(e)}>
          <input
            class="input"
            type="text"
            ref={(el) => queueMicrotask(() => el.focus())}
            placeholder={t("wk.add_ph")}
            aria-label={t("wk.add_ph")}
            value={draft()}
            onInput={(e) => setDraft(e.currentTarget.value)}
          />
        </form>
      </Show>
      <Show when={advanced()}>
        <Suspense>
          <Advanced
            group={group()}
            setGroup={setGroup}
            critical={critical()}
            setCritical={setCritical}
            layout={view()}
            filter={filter()}
            project={target()}
            views={(() => {
              const d = data();
              return d && d !== "error" ? d.views : [];
            })()}
            applyView={(v) => {
              setFilter(v.filter);
              setGroup(v.group);
              setView(v.layout);
            }}
          />
        </Suspense>
      </Show>
      <Show when={data() !== null} fallback={<Skeletons />}>
        <Show
          when={data() !== "error"}
          fallback={<ErrorCard what={t("kb.what")} retry={() => void refetch()} />}
        >
          <Show when={waiting().length > 0 || skills().length > 0}>
            <section class="wk-decide" aria-label={t("wk.decide")}>
              <h2>
                {t("wk.decide")} <span class="muted">{waiting().length + skills().length}</span>
              </h2>
              <For each={askedNow()}>
                {(item) => (
                  <div
                    class="wk-ask"
                    classList={{ current: current() === item.id, picked: picked().has(item.id) }}
                    data-id={item.id}
                    aria-current={current() === item.id ? "true" : undefined}
                    data-content
                  >
                    <span class="wk-ask-t">
                      <b>{item.title}</b>
                      <small class="muted">
                        {item.status === "test" ? t("wk.to_test") : (milestoneOf(item) ?? t("kb.proposed"))}
                      </small>
                    </span>
                    <span class="wk-ask-a">
                      <button
                        class="btn sm primary"
                        type="button"
                        onClick={() => void (item.status === "test" ? setOpened(item) : answer(item, "yes"))}
                      >
                        {item.status === "test" ? t("wk.look") : t("wk.yes")}
                      </button>
                      <Show when={item.status === "proposed"}>
                        <button class="btn sm" type="button" onClick={() => void answer(item, "later")}>
                          {t("wk.later")}
                        </button>
                        <button class="btn sm ghost" type="button" onClick={() => void answer(item, "no")}>
                          {t("wk.no")}
                        </button>
                        <Show when={duplicates(item, items())[0]}>
                          {(twin) => (
                            <button
                              class="btn sm ghost"
                              type="button"
                              title={t("triage.merge_hint", { title: twin().title })}
                              onClick={() => void merge(item, twin())}
                            >
                              {t("triage.merge")}
                            </button>
                          )}
                        </Show>
                      </Show>
                    </span>
                  </div>
                )}
              </For>
              <For each={allDecisions() ? skills() : []}>
                {(skill) => (
                  <div class="wk-ask" data-content>
                    <span class="wk-ask-t">
                      <b>{skill.name}</b>
                      <small class="muted">{skill.description}</small>
                    </span>
                    <span class="wk-ask-a">
                      <button
                        class="btn sm primary"
                        type="button"
                        onClick={() => void decideSkill(skill, true)}
                      >
                        {t("kb.keep")}
                      </button>
                      <button
                        class="btn sm ghost"
                        type="button"
                        onClick={() => void decideSkill(skill, false)}
                      >
                        {t("kb.discard")}
                      </button>
                    </span>
                  </div>
                )}
              </For>
              <Show when={waiting().length + skills().length > SHOWN_DECISIONS}>
                <button class="btn sm ghost wk-more" type="button" onClick={() => setAllDecisions((a) => !a)}>
                  {allDecisions()
                    ? t("wk.fewer")
                    : t("wk.see_all", { n: waiting().length + skills().length })}
                </button>
              </Show>
            </section>
          </Show>
          <Show
            when={items().length > 0 || milestones().length > 0}
            fallback={
              <Show
                when={target()}
                fallback={<EmptyBig title={t("kb.none")} text={t("kb.none_hint")} actions={[]} />}
              >
                {(p) => <Propose target={p()} done={() => void refetch()} />}
              </Show>
            }
          >
            <Show when={view() === "timeline"}>
              <Suspense fallback={<Skeleton height="200px" />}>
                <Timeline
                  milestones={milestones()}
                  items={items()}
                  critical={critical()}
                  compact={compact() && !advanced()}
                />
              </Suspense>
            </Show>
            <Show when={view() !== "timeline"}>
              <Show when={shown().length === 0 && filter().trim() !== ""}>
                <p class="muted wk-none">{t("wk.nothing")}</p>
              </Show>
              <For each={lanes()}>
                {(lane) => (
                  <div class="wk-lane">
                    <Show when={lane.title}>
                      <h2 class="wk-lane-t">{lane.title}</h2>
                    </Show>
                    <div
                      class={`kb-board ${view()}`}
                      ref={(el) => {
                        board = el;
                      }}
                      onPointerDown={onPointerDown}
                    >
                      {columns(lane.items, view() === "list")}
                    </div>
                  </div>
                )}
              </For>
            </Show>
          </Show>
        </Show>
      </Show>
      <Show when={drag()}>
        {(d) => (
          <div
            class="kb-ghost"
            style={{
              width: `${d().width}px`,
              transform: `translate(${d().x - d().dx}px, ${d().y - d().dy}px)`,
            }}
          >
            <Card item={items().find((i) => i.id === d().id) as BacklogItem} row={view() === "list"} />
          </div>
        )}
      </Show>
      <Show when={opened()}>
        {(i) => (
          <Panel
            item={i()}
            close={() => setOpened(null)}
            changed={() => {
              bumpBacklog();
              void refetch();
            }}
          />
        )}
      </Show>
    </main>
  );
}

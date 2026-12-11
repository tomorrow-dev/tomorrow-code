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
import { ask as askDaemon, refusal, refusalAll, send, state } from "../../data";
import { projectName } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Command } from "../../gen/Command";
import type { ProposedSkill } from "../../gen/ProposedSkill";
import { t } from "../../i18n";
import { createResource } from "../../resource";
import { navigate, param, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { inScope } from "../../shell/scope";
import { ask as prompt, toast } from "../../ui";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import { EmptyBig } from "../shared/EmptyBig";
import { backlogStamp, bumpBacklog, loadBacklog } from "./backlog";
import { parseFilter, type Row } from "./filter";
import { covered, duplicates, handled, type KeyAction, keyAction, STATE_OF, typing, workAsked } from "./keys";
import List, { Dot, dayLabel } from "./List";
import { merge } from "./merge";
import { asChip, CHIPS, type Chip, dueOf, GROUPS, groupOf, inChip, needsYou } from "./rows";
import {
  asScreen,
  asView,
  COLUMNS,
  type Column,
  column,
  RECENT_S,
  type Screen,
  VIEWS,
  type View,
} from "./work";
import "./backlog.css";
import "./work.css";
import { plainText } from "../session/md";
import { Rich } from "../session/Rich";

const Timeline = lazy(() => import("./Timeline"));
const Advanced = lazy(() => import("./Advanced"));
const Item = lazy(() => import("./Item"));
const Triage = lazy(() => import("./Triage"));
const Milestones = lazy(() => import("./Milestones"));

const MOVE_PX = 5;
const EDGE_PX = 40;
const VIEW_KEY = "tmrw.work.view";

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

/** A card of the board: the title, a badge only when it matters, the milestone and the date. */
function Card(props: {
  item: BacklogItem;
  milestone?: BacklogMilestone;
  dragging?: boolean;
  marked?: boolean;
  current?: boolean;
  picked?: boolean;
  open?: (item: BacklogItem) => void;
  onUndo?: (item: BacklogItem) => void;
}) {
  const item = () => props.item;
  const group = () => groupOf(item());
  const due = () => dueOf(item(), props.milestone);
  return (
    <div
      class="kb-card"
      classList={{
        dragging: props.dragging,
        marked: props.marked,
        done: item().status === "done",
        current: props.current,
        picked: props.picked,
      }}
      data-id={item().id}
      aria-current={props.current ? "true" : undefined}
      data-content
    >
      <span class="grip" role="img" aria-label={t("kb.grip", { title: plainText(item().title) })} />
      <button
        class="kb-title"
        type="button"
        aria-label={t("wk.open", { title: plainText(item().title) })}
        onClick={() => props.open?.(item())}
      >
        <Rich text={item().title} />
      </button>
      <Show when={group() === "turn" || group() === "blocked" || group() === "doing"}>
        <span
          class="kb-badge"
          classList={{ you: group() === "turn", bad: group() === "blocked", run: group() === "doing" }}
        >
          {group() === "turn" ? t("wl.turn") : group() === "blocked" ? t("wl.blocked") : t("wl.working")}
        </span>
      </Show>
      <div class="kb-meta">
        <Show when={props.milestone}>{(m) => <span class="kb-ms">{m().title}</span>}</Show>
        <Show when={!project()}>
          <span class="kb-proj muted">
            <span class={`pdot p${state.projects.find((p) => p.id === item().project)?.color ?? 0}`} />
            {projectName(item().project)}
          </span>
        </Show>
        <span class="kb-due">{due() ? dayLabel(due() as string) : "—"}</span>
      </div>
      <Show when={item().status === "done" && item().links.some((l) => l.kind === "pr")}>
        <button class="btn sm ghost" type="button" onClick={() => void props.onUndo?.(item())}>
          {t("kb.undo_delivery")}
        </button>
      </Show>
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

/** The shape of the list while it loads: no spinner, no jump when the rows arrive. */
function Skeletons() {
  return (
    <div class="wl-list" aria-busy="true">
      <SkeletonWord />
      <For each={[0, 1, 2]}>
        {() => (
          <section>
            <div class="wl-group">
              <Skeleton width="30%" />
            </div>
            <For each={[0, 1]}>
              {() => (
                <div class="wl-row">
                  <Skeleton width="100%" height="16px" />
                </div>
              )}
            </For>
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
  const milestoneFor = (i: BacklogItem) =>
    milestones().find((m) => m.id === i.milestone && m.project === i.project);
  const milestoneOf = (i: BacklogItem) => milestoneFor(i)?.title;

  const screen = (): Screen => asScreen(param("v")) ?? asView(localStorage.getItem(VIEW_KEY)) ?? "board";
  /** The layout in use: milestones and ideas are screens of their own, not layouts. */
  const view = (): View => {
    const s = screen();
    return s === "milestones" || s === "triage" ? (asView(localStorage.getItem(VIEW_KEY)) ?? "board") : s;
  };
  const setScreen = (s: Screen) => {
    if (s === "list" || s === "board" || s === "timeline") localStorage.setItem(VIEW_KEY, s);
    navigate(`/work?v=${s}`, { replace: true });
  };
  const chip = (): Chip => asChip(param("c")) ?? "all";
  const setChip = (c: Chip) =>
    navigate(`/work?v=${view()}${c === "all" ? "" : `&c=${c}`}`, { replace: true });
  const [filter, setFilter] = createSignal("");
  const [filtering, setFiltering] = createSignal(false);
  const [advanced, setAdvanced] = createSignal(false);
  const [adding, setAdding] = createSignal(false);
  const [draft, setDraft] = createSignal("");
  const [allDone, setAllDone] = createSignal(false);
  const [opened, setOpened] = createSignal<BacklogItem | null>(null);
  createEffect(() => {
    const id = param("item");
    const found = id ? items().find((i) => i.id === id) : undefined;
    if (found) setOpened(found);
  });
  /** The panel shows the item as the list now knows it, so a change made there is seen there. */
  const open = createMemo(() => {
    const o = opened();
    return o ? (items().find((i) => i.id === o.id) ?? null) : null;
  });
  const close = () => {
    setOpened(null);
    if (param("item"))
      navigate(location.pathname + location.search.replace(/[?&]item=[^&]*/, ""), { replace: true });
  };

  const now = Date.now();
  const shown = createMemo(() => {
    const keep = parseFilter(filter());
    return items().filter(
      (i) =>
        inChip(chip(), i, milestoneFor(i), now) &&
        keep({ item: i, milestone: milestoneOf(i) ?? "" } satisfies Row),
    );
  });
  const needing = createMemo(() => items().filter(needsYou).length);
  const ideas = createMemo(() => items().filter((i) => i.status === "proposed"));
  const count = (c: Chip) => items().filter((i) => inChip(c, i, milestoneFor(i), now)).length;
  const recent = (i: BacklogItem) => allDone() || Date.now() / 1000 - i.updated_at < RECENT_S;
  /** The cards of a column of the board: ideas are not on it. */
  const cards = (col: Column) =>
    col.statuses.flatMap((s) => shown().filter((i) => i.status === s && (col.id !== "done" || recent(i))));
  const hiddenDone = () =>
    shown().filter((i) => i.status === "done").length - cards(COLUMNS[4] as Column).length;
  const [showDone, setShowDone] = createSignal(false);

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

  /** The three answers to an idea; each is one tap and can be undone. */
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
      label: t(verdict === "yes" ? "wk.accepted" : verdict === "later" ? "wt.later_done" : "wt.never_done", {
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
      toast(t("wl.created", { title }), {
        undo: () => {
          const made = items().find((i) => i.project === target() && i.title === title);
          if (made) void send({ cmd: "backlog_remove", id: made.id }).then(() => bumpBacklog());
        },
      });
      bumpBacklog();
    }
  };
  /** Asks the assistant to add a milestone: the name and the date are all it needs. */
  const addMilestone = async () => {
    const name = await prompt(t("wm.add_title"));
    if (!name) return;
    const date = await prompt(t("wm.add_date"));
    const reply = await askDaemon({
      cmd: "intent",
      text: `${t("wm.add")}: ${name}${date ? `, ${date}` : ""}`,
      project: target() || null,
      autonomous: null,
    });
    toast(reply ? t("wm.add_sent") : t("wi.error"), { error: !reply });
  };

  /** What the keys walk through, in the order of the screen. */
  const order = (): BacklogItem[] => {
    const v = screen();
    if (v === "list")
      return GROUPS.flatMap((g) =>
        g.id === "done" && !showDone() ? [] : shown().filter((i) => groupOf(i) === g.id),
      );
    if (v === "board") return COLUMNS.flatMap((c) => cards(c));
    return [];
  };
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
    const g = GROUPS.find((x) => x.id === groupOf(item));
    const list = order().filter((i) => groupOf(i) === g?.id);
    setHeard(
      t("kb.current", {
        title: item.title,
        col: t(g?.label ?? "wl.next"),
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
  /** Left and right on the board: the item at the same height in the neighbouring column. */
  const sideways = (by: number) => {
    const item = currentItem();
    if (!item || screen() !== "board") return step(by);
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
        setFiltering(true);
        return queueMicrotask(() => filterBox?.focus());
      case "view": {
        const at = VIEWS.findIndex((v) => v.id === view());
        return setScreen((VIEWS[(at + 1) % VIEWS.length] as { id: View }).id);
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
    if (e.defaultPrevented || typing(e.target) || covered() || screen() === "triage") return;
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

  const subtitle = () =>
    project()
      ? t("wl.sub", { project: projectName(project()), n: items().length, m: needing() })
      : t("wl.sub_all", { n: items().length, m: needing() });
  const empty = () => items().length === 0 && milestones().length === 0;

  return (
    <main class="page pg-backlog wk">
      <p class="sr" role="status" aria-live="polite">
        {heard()}
      </p>
      <Show when={screen() !== "triage" && screen() !== "milestones"}>
        <header class="wl-head">
          <h1>{t("wl.title")}</h1>
          <p class="muted">
            <Show when={data() !== null} fallback={<Skeleton width="16em" />}>
              {subtitle()}
            </Show>
          </p>
        </header>
        <div class="wl-bar">
          <div class="seg wl-tabs" role="tablist" aria-label={t("wl.layout")}>
            <For each={VIEWS}>
              {(v) => (
                <button
                  type="button"
                  role="tab"
                  aria-selected={view() === v.id}
                  onClick={() => setScreen(v.id)}
                >
                  {t(v.label)}
                </button>
              )}
            </For>
          </div>
          <Show when={view() !== "timeline"}>
            <button
              class="btn sm ghost wl-filter"
              type="button"
              aria-expanded={filtering()}
              onClick={() => setFiltering((f) => !f)}
            >
              <Icon name="search" /> {t("wl.filter")}
              {chip() !== "all" && " •"}
            </button>
          </Show>
        </div>
        <Show when={filtering() && view() !== "timeline"}>
          <div class="wl-filtering">
            <input
              class="input wk-filter"
              type="search"
              placeholder={t("wl.filter_ph")}
              aria-label={t("wl.filter")}
              ref={filterBox}
              aria-keyshortcuts="/"
              value={filter()}
              onInput={(e) => setFilter(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Escape" && e.currentTarget.blur()}
            />
            <button
              class="btn sm ghost"
              type="button"
              aria-expanded={advanced()}
              onClick={() => setAdvanced((a) => !a)}
            >
              {t("wk.advanced")}
            </button>
          </div>
        </Show>
        <Show when={filtering() && view() !== "timeline"}>
          <div class="wl-chips" role="group" aria-label={t("wl.views")}>
            <For each={CHIPS}>
              {(c) => (
                <button
                  class="wl-chip"
                  type="button"
                  aria-pressed={chip() === c.id}
                  onClick={() => setChip(c.id)}
                >
                  {t(c.label)} <span class="wl-c">{count(c.id)}</span>
                </button>
              )}
            </For>
          </div>
        </Show>
        <Show when={filtering() && advanced()}>
          <Suspense>
            <Advanced
              layout={view()}
              filter={filter()}
              project={target()}
              views={(() => {
                const d = data();
                return d && d !== "error" ? d.views : [];
              })()}
              applyView={(v) => {
                setFilter(v.filter);
                setScreen(v.layout);
              }}
            />
          </Suspense>
        </Show>
        <Show when={view() === "list"}>
          <Show
            when={adding()}
            fallback={
              <button class="wl-quick" type="button" onClick={() => setAdding(true)}>
                <Icon name="plus" /> <span>{t("wl.quick")}</span>
                <kbd class="wl-kbd">C</kbd>
              </button>
            }
          >
            <form class="wl-quick open" onSubmit={(e) => void add(e)}>
              <input
                type="text"
                ref={(el) => queueMicrotask(() => el.focus())}
                placeholder={t("wl.quick_ph")}
                aria-label={t("wl.quick")}
                value={draft()}
                onInput={(e) => setDraft(e.currentTarget.value)}
                onKeyDown={(e) => e.key === "Escape" && setAdding(false)}
              />
            </form>
          </Show>
        </Show>
      </Show>
      <div
        class="wl-split"
        classList={{ on: open() !== null && screen() !== "triage" && screen() !== "milestones" }}
      >
        <div class="wl-left">
          <Show when={data() !== null} fallback={<Skeletons />}>
            <Show
              when={data() !== "error"}
              fallback={
                <div class="card empty-big err-card" role="alert">
                  <b>{t("we.err_t")}</b>
                  <p>{t("we.err_p")}</p>
                  <div class="ob-acts">
                    <button class="btn sm primary" type="button" onClick={() => void refetch()}>
                      {t("wl.retry")}
                    </button>
                  </div>
                </div>
              }
            >
              <Show
                when={!empty()}
                fallback={
                  <Show
                    when={target()}
                    fallback={<EmptyBig title={t("kb.none")} text={t("kb.none_hint")} actions={[]} />}
                  >
                    {(p) => <Propose target={p()} done={() => void refetch()} />}
                  </Show>
                }
              >
                <Show when={screen() === "milestones"}>
                  <Suspense fallback={<Skeleton height="200px" />}>
                    <Milestones
                      milestones={milestones()}
                      items={items()}
                      project={target()}
                      subtitle={project() ? projectName(project()) : ""}
                      add={() => void addMilestone()}
                      back={() => setScreen(view())}
                      open={(i) => setOpened(i)}
                    />
                  </Suspense>
                </Show>
                <Show when={screen() === "triage"}>
                  <Suspense fallback={<Skeleton height="200px" />}>
                    <Triage
                      ideas={ideas()}
                      items={items()}
                      milestone={milestoneOf}
                      answer={(i, v) => answer(i, v)}
                      merge={(a, b) => void merge(a, b)}
                      back={() => setScreen(view())}
                    />
                  </Suspense>
                </Show>
                <Show when={screen() === "timeline"}>
                  <Suspense fallback={<Skeleton height="200px" />}>
                    <Timeline
                      milestones={milestones()}
                      items={items()}
                      open={setOpened}
                      openMilestones={() => setScreen("milestones")}
                      add={() => void addMilestone()}
                    />
                  </Suspense>
                </Show>
                <Show when={screen() === "list"}>
                  <Show when={shown().length === 0}>
                    <p class="muted wk-none">
                      {chip() === "blocked" && filter().trim() === ""
                        ? `${t("we.blocked_t")}. ${t("we.blocked_p")}`
                        : t("wk.nothing")}
                    </p>
                  </Show>
                  <List
                    items={shown()}
                    milestone={milestoneFor}
                    current={current()}
                    picked={picked()}
                    open={setOpened}
                    showDone={showDone()}
                    toggleDone={() => setShowDone((d) => !d)}
                    sortIdeas={() => setScreen("triage")}
                    showProject={!project()}
                    project={(i) => projectName(i.project)}
                  />
                  <Show when={skills().length > 0}>
                    <section class="wk-decide" aria-label={t("kb.skills")}>
                      <h2>{t("kb.skills")}</h2>
                      <For each={skills()}>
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
                    </section>
                  </Show>
                </Show>
                <Show when={screen() === "board"}>
                  <Show when={shown().length === 0}>
                    <p class="muted wk-none">{t("wk.nothing")}</p>
                  </Show>
                  <div class="kb-board" ref={(el) => (board = el)} onPointerDown={onPointerDown}>
                    <For each={COLUMNS}>
                      {(col) => (
                        <section
                          class="kb-col"
                          data-col={col.id}
                          classList={{ target: over()?.col === col.id }}
                          aria-label={t(col.label)}
                        >
                          <div class="kb-head">
                            <Dot kind={col.dot} />
                            <b>{t(col.label)}</b>
                            <span class="muted">{cards(col).length}</span>
                          </div>
                          <For each={cards(col)}>
                            {(item) => (
                              <Card
                                item={item}
                                milestone={milestoneFor(item)}
                                dragging={drag()?.id === item.id}
                                marked={over()?.col === col.id && over()?.before === item.id}
                                current={current() === item.id}
                                picked={picked().has(item.id)}
                                open={setOpened}
                                onUndo={undoDelivery}
                              />
                            )}
                          </For>
                          <Show when={cards(col).length === 0}>
                            <div class="kb-empty muted">{t("kb.empty_col")}</div>
                          </Show>
                          <Show when={col.id === "done" && hiddenDone() > 0 && !allDone()}>
                            <button class="btn sm ghost" type="button" onClick={() => setAllDone(true)}>
                              {t("wk.show_done", { n: hiddenDone() })}
                            </button>
                          </Show>
                          <div
                            class="kb-end"
                            classList={{ marked: over()?.col === col.id && over()?.before === null }}
                          />
                        </section>
                      )}
                    </For>
                  </div>
                </Show>
              </Show>
            </Show>
          </Show>
        </div>
        <Show when={open()}>
          {(i) => (
            <Suspense>
              <Item
                item={i()}
                items={items()}
                milestone={milestoneFor(i())}
                close={close}
                changed={() => {
                  bumpBacklog();
                  void refetch();
                }}
              />
            </Suspense>
          )}
        </Show>
      </div>
      <Show when={drag()}>
        {(d) => (
          <div
            class="kb-ghost"
            style={{
              width: `${d().width}px`,
              transform: `translate(${d().x - d().dx}px, ${d().y - d().dy}px)`,
            }}
          >
            <Card item={items().find((i) => i.id === d().id) as BacklogItem} />
          </div>
        )}
      </Show>
    </main>
  );
}

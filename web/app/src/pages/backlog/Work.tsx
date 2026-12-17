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
import { ask as askDaemon, asksYou, refusal, refusalAll, send, state } from "../../data";
import { decisionTitle, dueIn, mergeChecking } from "../../decisions";
import { itemOfTicket, stepCount, workingOn } from "../../doing/rules";
import { nowSecs, projectName } from "../../format";
import type { BacklogColumn } from "../../gen/BacklogColumn";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Command } from "../../gen/Command";
import type { ProposedSkill } from "../../gen/ProposedSkill";
import { type Key, t } from "../../i18n";
import { createResource } from "../../resource";
import { navigate, param, project, setProject } from "../../router";
import { Icon } from "../../shell/Icon";
import { inScope, scopedProject, scopeKnown, waitingForYou } from "../../shell/scope";
import { phone, ask as prompt, toast } from "../../ui";
import { ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { PageHeader } from "../../ui/PageHeader";
import { panelWidth } from "../../ui/Panel";
import { Skeleton } from "../../ui/Skeleton";
import { TipOfDay } from "../../ui/TipOfDay";
import { plainText } from "../session/md";
import { Rich } from "../session/Rich";
import { EmptyBig } from "../shared/EmptyBig";
import { setOpenDecision } from "../view/openDecision";
import { PilotSwitch } from "../view/PilotSwitch";
import { BOARD, backlogStamp, bumpBacklog, createBoard, LANES, laneColumns, loadBacklog } from "./backlog";
import { parseFilter } from "./filter";
import { covered, duplicates, handled, type KeyAction, keyAction, STATE_OF, typing, workAsked } from "./keys";
import List, {
  actionsOf,
  ItemBadge,
  ItemCost,
  ItemDrift,
  ItemGoalDrift,
  More,
  ProjectTag,
  StatusIcon,
  When,
} from "./List";
import { merge } from "./merge";
import { paceOf, setLastPace } from "./pace";
import { asChip, type Chip, decidedByYou, dueOf, groupOf, inChip, liveStatus } from "./rows";
import { asScreen, asView, type Screen, VIEWS, type View } from "./work";
import "./backlog.css";
import "./work.css";

const Timeline = lazy(() => import("./Timeline"));
const Graph = lazy(() => import("./Graph"));
const Advanced = lazy(() => import("./Advanced"));
const Item = lazy(() => import("./Item"));
const Triage = lazy(() => import("./Triage"));
const Milestones = lazy(() => import("./Milestones"));

const MOVE_PX = 5;
const VIEW_KEY = "tmrw.work.view";

/** The title of each column of the board. */
export const LABEL: Record<BacklogColumn, Key> = {
  proposed: "kb.proposed",
  framing: "kb.framing",
  todo: "kb.ready",
  doing: "kb.doing",
  test: "kb.test",
  done: "kb.done",
};
/** The column of a state: a ready item waits with what is to do, a blocked one stays in progress. */
export const columnOf = (s: BacklogStatus): BacklogColumn =>
  s === "ready" ? "todo" : s === "blocked" ? "doing" : s;
/** The lane of the board a state shows in. */
const laneOf = (s: BacklogStatus): BacklogColumn => {
  const c = columnOf(s);
  return c === "test" ? "doing" : c;
};
const PRIORITY = { urgent: 0, high: 1, normal: 2, low: 3 } as const;
type Sort = "recent" | "priority";

interface Drag {
  id: string;
  x: number;
  y: number;
  width: number;
  /** Where the pointer holds the card. */
  dx: number;
  dy: number;
}

/** A card of the board: its state, its title, then the project, what the state does not say, and its last change. */
function Card(props: {
  item: BacklogItem;
  showProject: boolean;
  /** It waits for a decision of the person: « À toi » lists it, the card says so without being repeated. */
  forYou?: boolean;
  dragging?: boolean;
  current?: boolean;
  picked?: boolean;
  open?: (item: BacklogItem) => void;
  /** The items loaded, to say which undelivered one it waits for. */
  all?: BacklogItem[];
  /** The handlers that open its action menu, right click and long press. */
  menu?: ReturnType<ReturnType<typeof useActionMenu<BacklogItem>>["on"]>;
  /** Done and proved: the card carries its answer, Valider, as « À relire » says. */
  validate?: () => void;
  /** The state it shows when its work began before its file says so (`liveStatus`). */
  status?: BacklogStatus;
}) {
  const item = () => (props.status ? { ...props.item, status: props.status } : props.item);
  const subs = () => (props.all ?? []).filter((it) => it.parent === item().id);
  const subsDone = () => subs().filter((it) => it.status === "done").length;
  const live = () => workingOn(state.sessions, item().project, item().id);
  const plan = () =>
    live().reduce(
      (sum, s) => ({
        done: sum.done + (s.progress?.finished ?? 0),
        total: sum.total + (s.progress?.total ?? 0),
      }),
      { done: 0, total: 0 },
    );
  const agents = () =>
    live().flatMap((s) => s.running.filter((task) => task.kind === "agent" && task.state === "working"))
      .length;
  return (
    <div
      class="wk-card"
      classList={{
        dragging: props.dragging,
        current: props.current,
        picked: props.picked,
        waiting: item().status === "todo" || item().status === "ready",
      }}
      data-id={item().id}
      title={item().estimate ? t("wk.size", { days: item().estimate! }) : undefined}
      aria-current={props.current ? "true" : undefined}
      {...props.menu}
    >
      <div class="wk-card-top">
        <StatusIcon item={item()} />
        <button
          class="wk-card-title"
          type="button"
          aria-label={t("wk.open", { title: plainText(item().title) })}
          onClick={() => props.open?.(item())}
        >
          <Rich text={item().title} />
        </button>
      </div>
      <div class="wk-card-meta">
        <Show when={props.showProject}>
          <ProjectTag id={item().project} />
        </Show>
        <Show when={props.forYou && !props.validate}>
          <span class="sbadge you">{t("wk.for_you")}</span>
        </Show>
        <Show when={!props.forYou && mergeChecking(item())}>
          <span class="sbadge test" title={t("wk.checking_title")}>
            {t("wk.checking")}
          </span>
        </Show>
        <ItemBadge item={item()} all={props.all} />
        <Show when={subs().length > 0}>
          <span class="wk-card-subs" title={t("wk.subs", { done: subsDone(), total: subs().length })}>
            {subsDone()}/{subs().length}
          </span>
        </Show>
        <Show
          when={stepCount(item())}
          fallback={
            <Show when={plan().total > 0}>
              <span class="wk-card-subs" title={t("wk.plan", { done: plan().done, total: plan().total })}>
                {plan().done}/{plan().total}
              </span>
            </Show>
          }
        >
          {(c) => (
            <span class="wk-card-subs" title={t("wk.steps_title", { n: c().done, of: c().of })}>
              {c().done}/{c().of}
            </span>
          )}
        </Show>
        <Show when={agents() > 0}>
          <span class="wk-card-subs" title={t("wk.agents", { n: agents() })}>
            <Icon name="bot" /> {agents()}
          </span>
        </Show>
        <ItemCost item={item()} />
        <ItemDrift item={item()} />
        <ItemGoalDrift item={item()} />
        <When at={item().updated_at} />
      </div>
      <Show when={props.validate}>
        {(go) => (
          <div class="wk-card-acts">
            <button class="btn sm primary" type="button" onClick={() => go()()}>
              {t("wk.validate")}
            </button>
          </div>
        )}
      </Show>
    </div>
  );
}

const FOLDED_KEY = "tmrw.work.propose_folded.";
const isFolded = (project: string) => {
  try {
    return localStorage.getItem(FOLDED_KEY + project) === "1";
  } catch {
    return false;
  }
};

/** An empty project: its plan proposed from the repository, the goal being the only question; a band above the columns, folded at will. */
function Propose(props: { target: string; done: () => void }) {
  const [goal, setGoal] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [folded, setFolded] = createSignal(isFolded(props.target));
  const fold = (on: boolean) => {
    setFolded(on);
    try {
      if (on) localStorage.setItem(FOLDED_KEY + props.target, "1");
      else localStorage.removeItem(FOLDED_KEY + props.target);
    } catch {
      /* folding stays for this visit */
    }
  };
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
      class="wk-band rm-propose"
      classList={{ folded: folded() }}
      title={t("rm.propose_hint")}
      onSubmit={(e) => {
        e.preventDefault();
        void run();
      }}
    >
      <button
        class="btn sm ghost icon"
        type="button"
        aria-expanded={!folded()}
        aria-label={t(folded() ? "rm.unfold" : "rm.fold")}
        title={t(folded() ? "rm.unfold" : "rm.fold")}
        onClick={() => fold(!folded())}
      >
        <Icon name={folded() ? "right" : "down"} />
      </button>
      <b>{t("kb.none")}</b>
      <Show when={!folded()}>
        <input
          type="text"
          name="goal"
          placeholder={t("rm.goal")}
          aria-label={t("rm.goal")}
          value={goal()}
          onInput={(e) => setGoal(e.currentTarget.value)}
        />
        <button class="btn sm primary" type="submit" disabled={busy()}>
          {t("rm.propose")}
        </button>
      </Show>
    </form>
  );
}

/** The shape of a column while its first page comes: no spinner, no jump when the cards arrive. */
function Skeletons() {
  return (
    <For each={[0, 1, 2, 3]}>
      {() => (
        <div class="wk-card" aria-hidden="true">
          <Skeleton width="80%" />
          <Skeleton width="40%" />
        </div>
      )}
    </For>
  );
}

export default function Work() {
  const board = createBoard(scopedProject);
  const cardMenu = useActionMenu<BacklogItem>();
  /** What the board has loaded, every column. */
  const loaded = createMemo(() =>
    BOARD.flatMap((c) => board.cols()[c].items).filter((i) => inScope(i.project)),
  );

  /** `?view=` is read as `?v=`: an address typed or shared by hand opens the same screen. On a phone the list reads
   * first: one column at a time hides the others behind a swipe. */
  const screen = (): Screen =>
    asScreen(param("v") ?? param("view")) ??
    asView(localStorage.getItem(VIEW_KEY)) ??
    (phone() ? "list" : "board");
  /** The layout in use: milestones and ideas are screens of their own, not layouts. */
  const view = (): View => {
    const s = screen();
    return s === "milestones" || s === "triage" ? (asView(localStorage.getItem(VIEW_KEY)) ?? "board") : s;
  };
  /** Changes the parameters of the address, the others kept. */
  const at = (changes: Record<string, string | null>) => {
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(changes)) {
      if (v === null) q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    navigate(`/work${s ? `?${s}` : ""}`, { replace: true });
  };
  const setScreen = (s: Screen) => {
    // The timeline is not kept as the usual layout: it is offered only while something has a date.
    if (s === "list" || s === "board" || s === "graph") localStorage.setItem(VIEW_KEY, s);
    at({ v: s });
  };
  const chip = (): Chip => asChip(param("c")) ?? "all";
  const setChip = (c: Chip) => at({ c: c === "all" ? null : c });

  /** The whole backlog, only for the screens that need it all, or an item asked by the address and not loaded. */
  const [all] = createResource(
    () =>
      screen() === "timeline" ||
      screen() === "graph" ||
      screen() === "milestones" ||
      screen() === "triage" ||
      (!!param("item") && !loaded().some((i) => i.id === param("item")))
        ? { p: project(), v: backlogStamp() }
        : false,
    loadBacklog,
    { initialValue: null },
  );
  const allItems = createMemo(() => {
    const d = all();
    return d && d !== "error" ? d.items.filter((i) => inScope(i.project)) : [];
  });
  const opened = createMemo(() => {
    const id = param("item");
    return id ? (loaded().find((i) => i.id === id) ?? allItems().find((i) => i.id === id) ?? null) : null;
  });
  /** The items known, for what an item says of the others (what it waits for, its twins). */
  const known = () => (allItems().length > 0 ? allItems() : loaded());
  const rest = () => {
    const d = all();
    return d && d !== "error" ? d : board.rest();
  };
  const milestones = createMemo(() => (rest()?.milestones ?? []).filter((m) => inScope(m.project)));
  /** The layouts offered: the timeline only once something has a date, an empty chart helps no one; open, it stays. */
  const views = createMemo(() => {
    const dated = milestones().some((m) => m.due) || loaded().some((i) => dueOf(i));
    return VIEWS.filter((v) => v.id !== "timeline" || dated || view() === "timeline");
  });
  /** The minutes before the first decision on the cards of « À toi » applies its recommendation by itself. */
  const nextDue = () => {
    const mine = new Set(yours().map((i) => `${i.project}#${i.id}`));
    const left = state.decisions
      .filter((d) => asksYou(d) && mine.has(`${d.project ?? ""}#${itemOfTicket(d.ticket) ?? ""}`))
      .map(dueIn)
      .filter((n) => n !== null);
    return left.length > 0 ? Math.min(...left) : null;
  };
  /** The cards that need you, whatever their step: a question waits on them, a test or a block. */
  const yours = createMemo(() => {
    const asked = new Set(
      state.decisions
        .filter((d) => asksYou(d) && inScope(d.project))
        .map((d) => `${d.project ?? ""}#${itemOfTicket(d.ticket) ?? ""}`),
    );
    return decidedByYou(
      loaded().filter((i) => inScope(i.project)),
      asked,
    );
  });
  /** The decisions that wait with no item behind them: they have no card, so « À toi » lists them itself. */
  const loose = createMemo(() =>
    waitingForYou().flatMap((w) => (w.kind === "decision" && !itemOfTicket(w.d.ticket) ? [w.d] : [])),
  );
  const yourIds = createMemo(() => new Set(yours().map((i) => i.id)));
  /** What the person does for an item of « À toi », said first on its chip: merge, answer, or review. */
  const verbOf = (i: BacklogItem): Key => {
    const d = state.decisions.find(
      (x) => asksYou(x) && x.project === i.project && itemOfTicket(x.ticket) === i.id,
    );
    if (d) return d.kind === "delivery" ? "wk.verb_merge" : "wk.verb_answer";
    if (i.status === "blocked") return "wk.verb_relaunch";
    return groupOf(i) === "review" ? "wk.verb_review" : "wk.verb_answer";
  };
  const milestoneFor = (i: BacklogItem) =>
    milestones().find((m) => m.id === i.milestone && m.project === i.project);
  const milestoneOf = (i: BacklogItem) => milestoneFor(i)?.title;

  const openItem = (i: BacklogItem) => at({ item: i.id });
  const close = () => at({ item: null });

  const [filter, setFilter] = createSignal("");
  const [sort, setSort] = createSignal<Sort>("recent");
  const [advanced, setAdvanced] = createSignal(false);
  const [adding, setAdding] = createSignal(false);
  /** The state a new item takes, when a column's « + » opened the form. */
  const [addTo, setAddTo] = createSignal<BacklogStatus | null>(null);
  const addIn = (status: BacklogStatus | null) => {
    setAddTo(status);
    setAdding(true);
  };
  const [draft, setDraft] = createSignal("");
  const [full, setFull] = createSignal(false);
  const [extra, setExtra] = createSignal({ description: "", priority: "", labels: "", parent: "" });
  const setExtraField = (key: keyof ReturnType<typeof extra>, value: string) =>
    setExtra({ ...extra(), [key]: value });
  const [showDone, setShowDone] = createSignal(false);
  /** A filter, a quick view or a sort reads every item: the columns load to the end. */
  const whole = () => filter().trim() !== "" || chip() !== "all" || sort() !== "recent";
  createEffect(() => {
    if (whole()) for (const c of BOARD) board.more(c);
  });

  const now = Date.now();
  const shownBy = createMemo(() => {
    const keep = parseFilter(filter());
    const of = (c: BacklogColumn) => {
      const list = board
        .cols()
        [c].items.filter(
          (i) =>
            inScope(i.project) &&
            inChip(chip(), i, milestoneFor(i), now) &&
            keep({ item: i, milestone: milestoneOf(i) ?? "" }),
        );
      return sort() === "priority" ? list.sort((a, b) => PRIORITY[a.priority] - PRIORITY[b.priority]) : list;
    };
    return Object.fromEntries(BOARD.map((c) => [c, of(c)])) as Record<BacklogColumn, BacklogItem[]>;
  });
  const shown = (c: BacklogColumn) => shownBy()[c];
  /** The exact count of a column: the daemon's, or the items kept once a filter has read them all. */
  const count = (c: BacklogColumn): number =>
    whole() && board.cols()[c].next === null ? shown(c).length : (board.counts()?.[c] ?? shown(c).length);
  const total = () => BOARD.reduce((n, c) => n + count(c), 0);
  const ready = () => scopeKnown() && BOARD.every((c) => board.cols()[c].ready);
  const failed = () => BOARD.every((c) => board.cols()[c].error);
  /** The state a card shows: « doing » once its work began, whatever its file still says. */
  const live = (i: BacklogItem): BacklogStatus =>
    liveStatus(i, loaded(), workingOn(state.sessions, i.project, i.id).length > 0);
  /** The cards whose work began while their file says to frame or to do: they show in « En cours ». */
  const begun = createMemo(() =>
    BOARD.filter((c) => c !== "doing" && c !== "test").flatMap((c) =>
      shown(c).filter((i) => live(i) === "doing"),
    ),
  );
  /** The cards of a lane: in « En cours », what is in progress, then to review, then blocked. */
  const laneItems = (lane: BacklogColumn): BacklogItem[] =>
    lane === "doing"
      ? [
          ...shown("doing").filter((i) => i.status !== "blocked"),
          ...begun(),
          ...shown("test"),
          ...shown("doing").filter((i) => i.status === "blocked"),
        ]
      : shown(lane).filter((i) => !begun().includes(i));
  /** The count of a lane, the cards that moved to « En cours » counted there. */
  const laneCount = (lane: BacklogColumn) =>
    laneColumns(lane).reduce((n, c) => n + count(c), 0) +
    (lane === "doing" ? begun().length : -begun().filter((i) => laneOf(i.status) === lane).length);
  const laneReady = (lane: BacklogColumn) =>
    scopeKnown() && laneColumns(lane).every((c) => board.cols()[c].ready);
  const empty = () => ready() && !failed() && total() === 0 && !whole() && milestones().length === 0;
  /** An empty lane gives its width to the others: its head stays, to drop a card or add one. A reload after a change
   * of the backlog never unfolds it: only what the daemon answers does. */
  const folded = (lane: BacklogColumn) => laneReady(lane) && !whole() && laneItems(lane).length === 0;

  const [current, setCurrent] = createSignal<string | null>(null);
  const [picked, setPicked] = createSignal<Set<string>>(new Set<string>());
  const [heard, setHeard] = createSignal("");
  let filterBox: HTMLInputElement | undefined;

  const [drag, setDrag] = createSignal<Drag | null>(null);
  const [over, setOver] = createSignal<BacklogColumn | null>(null);
  let dragged = false;

  /** The column under the pointer. */
  const hit = (x: number, y: number): BacklogColumn | null => {
    const col = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-col]")?.dataset.col;
    return BOARD.find((c) => c === col) ?? null;
  };

  /** Moves an item to a column at once; « Annuler » puts it back. */
  const place = (item: BacklogItem, col: BacklogColumn) => {
    if (columnOf(item.status) === col) return;
    const status: BacklogStatus = col;
    void act({
      label: t("kb.moved", { title: plainText(item.title), col: t(LABEL[col]) }),
      target: `item:${item.id}`,
      key: "kanban",
      apply: () => {
        board.place({ ...item, status, updated_at: nowSecs() }, col);
        return () => board.place(item, columnOf(item.status));
      },
      run: async () => {
        const reason = await refusalAll([{ cmd: "backlog_set_status", id: item.id, status }]);
        bumpBacklog();
        return reason;
      },
      undo: async () => {
        await refusalAll([{ cmd: "backlog_set_status", id: item.id, status: item.status }]);
        bumpBacklog();
      },
    });
  };

  const skills = () => (rest()?.skills ?? []).filter((s) => inScope(s.project));
  const decideSkill = async (skill: ProposedSkill, keep: boolean) => {
    await act({
      label: t(keep ? "kb.kept" : "kb.discarded", { name: skill.name }),
      target: `skill:${skill.name}`,
      run: () =>
        refusalAll([
          { cmd: keep ? "keep_skill" : "discard_skill", project: skill.project, name: skill.name },
        ]),
    });
    bumpBacklog();
  };

  /** The three answers to an idea; each is one tap and can be undone. */
  const answer = async (item: BacklogItem, verdict: "yes" | "later" | "no") => {
    const own = known().filter((i) => i.project === item.project && i.id !== item.id);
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

  const target = () =>
    project() ||
    (state.projects.length === 1
      ? (state.projects[0]?.id ?? "")
      : (loaded()[0]?.project ?? state.projects[0]?.id ?? ""));
  const add = async (e: Event) => {
    e.preventDefault();
    const title = draft().trim();
    if (!title || !target()) return;
    const more = full() ? extra() : null;
    const status = addTo();
    setAddTo(null);
    const given = (value: string | undefined) => value?.trim() || undefined;
    setDraft("");
    setAdding(false);
    setFull(false);
    setExtra({ description: "", priority: "", labels: "", parent: "" });
    const made = await send({
      cmd: "backlog_create",
      project: target(),
      title,
      milestone: null,
      description: given(more?.description),
      priority: given(more?.priority),
      labels: given(more?.labels),
      parent: given(more?.parent),
      status: status ?? undefined,
    });
    if (made) {
      toast(t("wl.created", { title }), {
        undo: () => {
          const made = loaded().find((i) => i.project === target() && i.title === title);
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

  /** The sections of the list, the one at work first. */
  const LIST: BacklogColumn[] = ["doing", "test", "framing", "todo", "proposed", "done"];
  /** As on the board: « À relire » holds what is done and proved, the rest of the test column is still under way. */
  const listShown = (c: BacklogColumn): BacklogItem[] =>
    c === "doing"
      ? [...shown("doing"), ...shown("test").filter((i) => groupOf(i) !== "review")]
      : c === "test"
        ? shown("test").filter((i) => groupOf(i) === "review")
        : shown(c);
  const listCount = (c: BacklogColumn): number => {
    if (c !== "doing" && c !== "test") return count(c);
    const ready = board.cols().test.next === null ? listShown("test").length : count("test");
    return c === "test" ? ready : count("doing") + count("test") - ready;
  };
  const listColumn = (i: BacklogItem): BacklogColumn =>
    i.status === "test" && groupOf(i) !== "review" ? "doing" : columnOf(i.status);
  /** What the keys walk through, in the order of the screen. */
  const order = (): BacklogItem[] => {
    const v = screen();
    if (v === "list") return LIST.flatMap((c) => (c === "done" && !showDone() ? [] : listShown(c)));
    if (v === "board") return LANES.flatMap(laneItems);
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
    const onBoard = screen() === "board";
    const col = onBoard ? laneOf(item.status) : listColumn(item);
    const list = onBoard ? laneItems(col) : listShown(col);
    setHeard(
      t("kb.current", {
        title: plainText(item.title),
        col: t(LABEL[col]),
        at: list.findIndex((i) => i.id === item.id) + 1,
        total: onBoard ? laneCount(col) : listCount(col),
      }),
    );
    queueMicrotask(() =>
      document.querySelector(`[data-id="${CSS.escape(item.id)}"]`)?.scrollIntoView({ block: "nearest" }),
    );
  };
  const step = (by: number) => {
    const list = order();
    if (list.length === 0) return;
    const i = list.findIndex((x) => x.id === current());
    select(list[i < 0 ? (by > 0 ? 0 : list.length - 1) : Math.min(Math.max(i + by, 0), list.length - 1)]);
  };
  /** Left and right on the board: the item at the same height in the neighbouring column. */
  const sideways = (by: number) => {
    const item = currentItem();
    if (!item || screen() !== "board") return step(by);
    const from = LANES.indexOf(laneOf(item.status));
    for (let c = from + by; c >= 0 && c < LANES.length; c += by) {
      const list = laneItems(LANES[c] as BacklogColumn);
      if (list.length === 0) continue;
      const own = laneItems(LANES[from] as BacklogColumn).findIndex((i) => i.id === item.id);
      return select(list[Math.min(Math.max(own, 0), list.length - 1)]);
    }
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
        const i = views().findIndex((v) => v.id === view());
        return setScreen((views()[(i + 1) % views().length] as { id: View }).id);
      }
      case "open":
      case "edit":
        return first ? openItem(first) : undefined;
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
        return;
      case "accept":
      case "later":
      case "reject":
        for (const item of targets())
          if (item.status === "proposed")
            void answer(item, action === "accept" ? "yes" : action === "later" ? "later" : "no");
        return;
      case "merge": {
        const item = targets().find((i) => i.status === "proposed");
        const twin = item ? duplicates(item, known())[0] : undefined;
        if (!item || !twin) return void toast(t("triage.no_twin"));
        return void merge(item, twin);
      }
      default: {
        const status = STATE_OF[action];
        if (!status) return;
        for (const item of targets()) place(item, columnOf(status));
      }
    }
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || typing(e.target) || covered() || screen() === "triage") return;
    const action = keyAction(e);
    if (!action) return;
    // Enter on a button or a link is theirs; Escape with nothing chosen is the shell's, or the panel's.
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
    const el = (e.target as Element).closest<HTMLElement>(".wk-card[data-id], .wk-line[data-id]");
    if (!el || e.button !== 0 || e.pointerType === "touch") return;
    if ((e.target as Element).closest("a")) return;
    const item = loaded().find((i) => i.id === el.dataset.id);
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
      setOver(hit(m.clientX, m.clientY));
    };
    const end = (u: PointerEvent) => {
      const to = started && u.type === "pointerup" ? hit(u.clientX, u.clientY) : null;
      dragged = started;
      setTimeout(() => {
        dragged = false;
      });
      stop?.();
      if (!to) return;
      // A picked card carries the whole selection with it.
      const group = picked().has(item.id) ? targets() : [item];
      for (const one of group) if (screen() !== "board" || laneOf(one.status) !== to) place(one, to);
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
  const open = (i: BacklogItem) => {
    if (!dragged) openItem(i);
  };
  /** Ctrl or Cmd + click picks a line or a card, Shift + click picks the run from the current one. */
  let anchor: string | null = null;
  const onPickClick = (e: MouseEvent) => {
    if (!(e.ctrlKey || e.metaKey || e.shiftKey)) return;
    const el = (e.target as Element).closest<HTMLElement>("[data-id]");
    const list = order();
    const at = el ? list.findIndex((i) => i.id === el.dataset.id) : -1;
    if (at < 0) return;
    e.preventDefault();
    e.stopPropagation();
    const id = (list[at] as BacklogItem).id;
    const next = new Set(picked());
    const from = list.findIndex((i) => i.id === (anchor ?? current()));
    if (e.shiftKey && from >= 0)
      for (const i of list.slice(Math.min(from, at), Math.max(from, at) + 1)) next.add(i.id);
    else if (!next.delete(id)) next.add(id);
    anchor = id;
    setPicked(next);
    setCurrent(id);
    setHeard(t("kb.marked", { n: next.size }));
  };

  const sub = () => screen() === "milestones" || screen() === "triage";

  const pace = createMemo(() => paceOf(loaded(), nowSecs()));
  createEffect(() => setLastPace(pace()));

  return (
    <main
      class="wk-page pg-backlog"
      classList={{ side: !!opened() }}
      style={opened() ? { "--side": `${panelWidth()}px` } : undefined}
      ref={(el) => el.addEventListener("click", onPickClick, true)}
    >
      <p class="sr" role="status" aria-live="polite">
        {heard()}
      </p>
      <Show when={!sub()}>
        <PageHeader
          title={t("wl.title")}
          count={ready() && !failed() ? total() : undefined}
          action={
            <>
              <PilotSwitch project={target()} />
              <button
                class="btn sm primary wk-new"
                type="button"
                aria-keyshortcuts="c"
                aria-label={t("wk.new")}
                onClick={() => addIn(null)}
              >
                <Icon name="plus" /> <span class="wk-new-txt">{t("wk.new")}</span>
              </button>
            </>
          }
          bar={
            <>
              <label class="wk-filter">
                <Icon name="search" />
                <input
                  type="search"
                  name="filter"
                  ref={filterBox}
                  placeholder={t("wk.filter")}
                  title={t("wk.filter_hint")}
                  aria-label={t("wk.filter")}
                  aria-keyshortcuts="/"
                  value={filter()}
                  onInput={(e) => setFilter(e.currentTarget.value)}
                  onKeyDown={(e) => e.key === "Escape" && e.currentTarget.blur()}
                />
              </label>
              <Show when={project()}>
                <span class="wk-chip">
                  {t("wk.project_chip", { name: projectName(project()) })}
                  <button
                    type="button"
                    class="wk-chip-x"
                    title={t("wk.all_projects")}
                    aria-label={t("wk.all_projects")}
                    onClick={() => setProject("")}
                  >
                    <Icon name="x" />
                  </button>
                </span>
              </Show>
              <span class="grow" />
              <div class="seg" role="group" aria-label={t("wl.layout")}>
                <For each={views()}>
                  {(v) => (
                    <button type="button" aria-pressed={view() === v.id} onClick={() => setScreen(v.id)}>
                      {t(v.label)}
                    </button>
                  )}
                </For>
              </div>
              <Show when={view() !== "timeline" && view() !== "graph"}>
                <button
                  class="btn sm ghost"
                  type="button"
                  onClick={() => setSort((s) => (s === "recent" ? "priority" : "recent"))}
                >
                  {t(sort() === "recent" ? "wk.sort_recent" : "wk.sort_priority")}
                </button>
              </Show>
              <button
                class="btn sm ghost"
                type="button"
                aria-expanded={advanced()}
                onClick={() => setAdvanced((a) => !a)}
              >
                {t("wk.views")}
              </button>
            </>
          }
        />
        <Show when={advanced()}>
          <Suspense>
            <Advanced
              layout={view()}
              filter={filter()}
              project={target()}
              chip={chip()}
              setChip={setChip}
              views={rest()?.views ?? []}
              applyView={(v) => {
                setFilter(v.filter);
                setScreen(v.layout);
              }}
            />
          </Suspense>
        </Show>
        <Show when={adding()}>
          <form class="wk-quick" onSubmit={(e) => void add(e)}>
            <Icon name="plus" />
            <input
              type="text"
              name="title"
              ref={(el) => queueMicrotask(() => el.focus())}
              placeholder={t("wl.quick_ph")}
              aria-label={t("wl.quick")}
              value={draft()}
              onInput={(e) => setDraft(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Escape" && (setAddTo(null), setAdding(false))}
              onBlur={() => !full() && draft().trim() === "" && (setAddTo(null), setAdding(false))}
            />
            <button
              class="btn sm ghost"
              type="button"
              aria-expanded={full()}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => setFull(!full())}
            >
              {t(full() ? "wl.less" : "wl.more")}
            </button>
          </form>
          <Show when={full()}>
            <form class="wk-full" onSubmit={(e) => void add(e)}>
              <textarea
                name="description"
                rows="3"
                placeholder={t("wl.f_description")}
                aria-label={t("wl.f_description")}
                value={extra().description}
                onInput={(e) => setExtraField("description", e.currentTarget.value)}
              />
              <div class="wk-full-row">
                <select
                  name="priority"
                  aria-label={t("wl.f_priority")}
                  value={extra().priority}
                  onChange={(e) => setExtraField("priority", e.currentTarget.value)}
                >
                  <option value="">{t("wl.f_priority")}</option>
                  <option value="urgent">{t("wl.p_urgent")}</option>
                  <option value="soon">{t("wl.p_soon")}</option>
                  <option value="later">{t("wl.p_later")}</option>
                </select>
                <input
                  type="text"
                  name="labels"
                  placeholder={t("wl.f_labels")}
                  aria-label={t("wl.f_labels")}
                  value={extra().labels}
                  onInput={(e) => setExtraField("labels", e.currentTarget.value)}
                />
                <select
                  name="parent"
                  aria-label={t("wl.f_parent")}
                  value={extra().parent}
                  onChange={(e) => setExtraField("parent", e.currentTarget.value)}
                >
                  <option value="">{t("wl.f_parent")}</option>
                  <For each={loaded().filter((i) => i.project === target() && i.status !== "done")}>
                    {(i) => <option value={i.id}>{plainText(i.title)}</option>}
                  </For>
                </select>
                <button class="btn sm primary" type="submit" disabled={draft().trim() === ""}>
                  {t("wl.f_create")}
                </button>
              </div>
            </form>
          </Show>
        </Show>
      </Show>
      <div class="wk-body">
        <Show
          when={!failed()}
          fallback={
            <div class="card empty-big err-card" role="alert">
              <b>{t("we.err_t")}</b>
              <p>{t("we.err_p")}</p>
              <div class="ob-acts">
                <button class="btn sm primary" type="button" onClick={() => bumpBacklog()}>
                  {t("wl.retry")}
                </button>
              </div>
            </div>
          }
        >
          <Show when={empty() && target()}>{(p) => <Propose target={p()} done={() => bumpBacklog()} />}</Show>
          <Show
            when={!empty() || target()}
            fallback={
              <div class="wk-scroll">
                <EmptyBig title={t("kb.none")} text={t("kb.none_hint")} actions={[]} />
              </div>
            }
          >
            <Show when={screen() === "milestones"}>
              <div class="wk-scroll">
                <Suspense fallback={<Skeleton height="200px" />}>
                  <Milestones
                    milestones={milestones()}
                    items={allItems()}
                    project={target()}
                    progress={rest()?.progress?.[target()]}
                    subtitle={project() ? projectName(project()) : ""}
                    add={() => void addMilestone()}
                    back={() => setScreen(view())}
                    open={openItem}
                  />
                </Suspense>
              </div>
            </Show>
            <Show when={screen() === "triage"}>
              <div class="wk-scroll">
                <Suspense fallback={<Skeleton height="200px" />}>
                  <Triage
                    ideas={allItems().filter((i) => i.status === "proposed")}
                    items={allItems()}
                    milestone={milestoneOf}
                    answer={(i, v) => answer(i, v)}
                    merge={(a, b) => void merge(a, b)}
                    back={() => setScreen(view())}
                  />
                </Suspense>
              </div>
            </Show>
            <Show when={screen() === "timeline"}>
              <div class="wk-scroll wk-pad">
                <Show when={all() !== null} fallback={<Skeleton height="200px" />}>
                  <Suspense fallback={<Skeleton height="200px" />}>
                    <Timeline
                      milestones={milestones()}
                      items={allItems()}
                      open={openItem}
                      openMilestones={() => setScreen("milestones")}
                      add={() => void addMilestone()}
                    />
                  </Suspense>
                </Show>
              </div>
            </Show>
            <Show when={screen() === "graph"}>
              <div class="wk-scroll wk-pad">
                <Show when={all() !== null} fallback={<Skeleton height="200px" />}>
                  <Suspense fallback={<Skeleton height="200px" />}>
                    <Graph items={allItems()} milestones={milestones()} open={openItem} />
                  </Suspense>
                </Show>
              </div>
            </Show>
            <Show when={screen() === "list"}>
              <List
                sections={LIST}
                label={LABEL}
                pages={(c) => board.cols()[c]}
                shown={listShown}
                count={listCount}
                more={(c) => board.more(c)}
                current={current()}
                picked={picked()}
                open={open}
                over={over()}
                onPointerDown={onPointerDown}
                opened={opened()?.id ?? null}
                showDone={showDone()}
                toggleDone={() => setShowDone((d) => !d)}
                showProject={!project()}
                filtered={whole()}
                ready={ready()}
              >
                <Show when={skills().length > 0}>
                  <section class="wk-skills" aria-label={t("kb.skills")}>
                    <header class="wk-sec">
                      {t("kb.skills")}
                      <span class="muted">{skills().length}</span>
                    </header>
                    <For each={skills()}>
                      {(skill) => (
                        <div class="wk-skill">
                          <span class="wk-skill-t">
                            <b>{skill.name}</b>
                            <span class="muted">{skill.description}</span>
                          </span>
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
                        </div>
                      )}
                    </For>
                  </section>
                </Show>
              </List>
            </Show>
            <Show when={screen() === "board"}>
              <Show
                when={waitingForYou().length > 0}
                fallback={
                  <Show when={ready()}>
                    <p class="wk-yours-none muted txt-sm">{t("wk.yours_none")}</p>
                  </Show>
                }
              >
                <section class="wk-yours" aria-label={t("wk.yours")}>
                  <header class="wk-col-head wk-yours-t">
                    <b>{t("wk.yours")}</b>
                    <span class="muted">{waitingForYou().length}</span>
                    <Show when={nextDue()}>
                      {(n) => <span class="muted wk-yours-due">· {t("wk.due_in", { n: n() })}</span>}
                    </Show>
                  </header>
                  <div class="wk-yours-row">
                    <For each={yours()}>
                      {(item) => (
                        <button type="button" class="chip wk-yours-link" onClick={() => open(item)}>
                          <StatusIcon item={item} />
                          <b>{t(verbOf(item))}</b> <span class="wk-clip">{plainText(item.title)}</span>
                        </button>
                      )}
                    </For>
                    <Show when={loose().length > 0}>
                      <span class="muted txt-sm">{t("wk.yours_loose")}</span>
                      <For each={loose()}>
                        {(d) => (
                          <button
                            type="button"
                            class="chip wk-yours-link"
                            onClick={() => setOpenDecision(d.id)}
                          >
                            <b>{t(d.kind === "delivery" ? "wk.verb_merge" : "wk.verb_answer")}</b>{" "}
                            <span class="wk-clip">{decisionTitle(d)}</span>
                          </button>
                        )}
                      </For>
                    </Show>
                  </div>
                </section>
              </Show>
              <Show when={cardMenu.menu()}>
                {(m) => (
                  <ActionMenu at={m()} acts={actionsOf(m().of, () => open(m().of))} close={cardMenu.close} />
                )}
              </Show>
              <div
                class="wk-board"
                onPointerDown={onPointerDown}
                ref={(el) => {
                  // On a phone the board opens on « En cours », the work under way, not on the ideas.
                  let shown = false;
                  createEffect(() => {
                    if (shown || !phone() || !laneReady("doing")) return;
                    shown = true;
                    const lane = el.querySelector<HTMLElement>('[data-col="doing"]');
                    if (lane) el.scrollLeft = lane.offsetLeft - el.offsetLeft;
                  });
                }}
              >
                <For each={LANES}>
                  {(col) => (
                    <section
                      class="wk-col"
                      data-col={col}
                      classList={{ target: over() === col, folded: folded(col) }}
                      aria-label={t(LABEL[col])}
                    >
                      <header class="wk-col-head">
                        <b>{t(LABEL[col])}</b>
                        <Show when={laneReady(col)}>
                          <span class="muted">{laneCount(col)}</span>
                        </Show>
                        <Show when={col !== "done" && col !== "doing"}>
                          <button
                            class="btn sm ghost icon wk-col-add"
                            classList={{ shown: laneReady(col) && laneItems(col).length === 0 }}
                            type="button"
                            aria-label={t("wk.new_in", { col: t(LABEL[col]) })}
                            title={t("wk.new_in", { col: t(LABEL[col]) })}
                            onClick={() => addIn(col)}
                          >
                            <Icon name="plus" />
                          </button>
                        </Show>
                      </header>
                      <div class="wk-col-body wk-scroll">
                        <Show when={laneReady(col)} fallback={<Skeletons />}>
                          <For each={laneItems(col)}>
                            {(item) => (
                              <Card
                                item={item}
                                status={live(item)}
                                forYou={yourIds().has(item.id)}
                                showProject={!project()}
                                dragging={drag()?.id === item.id}
                                current={current() === item.id || opened()?.id === item.id}
                                picked={picked().has(item.id)}
                                open={open}
                                all={loaded()}
                                menu={cardMenu.on(item)}
                                validate={groupOf(item) === "review" ? () => place(item, "done") : undefined}
                              />
                            )}
                          </For>
                          <Show when={laneItems(col).length === 0 && laneReady(col) && whole()}>
                            <p class="wk-none muted">{t("wk.nothing")}</p>
                          </Show>
                          <For each={laneColumns(col)}>
                            {(c) => (
                              <More
                                pages={board.cols()[c]}
                                shown={shown(c).length}
                                total={count(c)}
                                load={() => board.more(c)}
                                quiet={whole()}
                              />
                            )}
                          </For>
                        </Show>
                      </div>
                    </section>
                  )}
                </For>
              </div>
            </Show>
          </Show>
        </Show>
      </div>
      <Show when={opened()}>
        {(i) => (
          <Suspense>
            <Item
              item={i()}
              items={known()}
              milestone={milestoneFor(i())}
              close={close}
              changed={bumpBacklog}
            />
          </Suspense>
        )}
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
            <Card item={loaded().find((i) => i.id === d().id) as BacklogItem} showProject={!project()} />
          </div>
        )}
      </Show>
      <TipOfDay place="work" />
    </main>
  );
}

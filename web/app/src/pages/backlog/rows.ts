import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Key } from "../../i18n";

/** The seven things an item can be, in the order of urgency: what is said to the person, never the stored status. */
export type Group = "turn" | "doing" | "review" | "blocked" | "next" | "ideas" | "done";

export const GROUPS: { id: Group; label: Key; dot: string }[] = [
  { id: "turn", label: "wl.turn", dot: "you" },
  { id: "doing", label: "wl.doing", dot: "run" },
  { id: "review", label: "wl.review", dot: "rev" },
  { id: "blocked", label: "wl.blocked", dot: "block" },
  { id: "next", label: "wl.next", dot: "next" },
  { id: "ideas", label: "wl.ideas", dot: "idea" },
  { id: "done", label: "wl.done", dot: "done" },
];

/** The states of an item whose work has not begun, as its file says. */
const UNSTARTED = new Set<BacklogStatus>(["framing", "ready", "todo"]);
/** The steps that show its work began: one ran, waits for its merge, merged, failed or was put aside. */
const STEP_BEGUN = new Set(["running", "waiting_decision", "done", "failed", "parked"]);
/** The states of a sub-item that show the work of its parent began. */
const SUB_BEGUN = new Set<BacklogStatus>(["doing", "test", "blocked", "done"]);

/**
 * The one state an item shows everywhere, its column, its badge and its sheet: its own, but « doing » once its work
 * began while its file still says to frame or to do (a step ran, a sub-item moved, an agent works on it: `busy`).
 */
export const liveStatus = (i: BacklogItem, all: readonly BacklogItem[] = [], busy = false): BacklogStatus =>
  UNSTARTED.has(i.status) &&
  (busy ||
    i.steps.some((s) => STEP_BEGUN.has(s.state)) ||
    all.some((c) => c.parent === i.id && c.project === i.project && SUB_BEGUN.has(c.status)))
    ? "doing"
    : i.status;

/** Ready for the person to validate: every step merged and every criterion proved. */
export const reviewReady = (i: BacklogItem): boolean =>
  i.steps.every((s) => s.state === "done") && i.criteria.every((c) => c.proof !== null);

/** To review only when there is really something to validate; work still under way reads as such. */
export const groupOf = (i: BacklogItem): Group => {
  if (i.status === "proposed") return "ideas";
  if (i.status === "done") return "done";
  if (i.status === "blocked") return "blocked";
  if (i.status === "test") return reviewReady(i) ? "review" : "doing";
  if (i.assignee === "you") return "turn";
  return i.status === "doing" ? "doing" : "next";
};

export type Chip = "all" | "mine" | "blocked" | "week";
export const CHIPS: { id: Chip; label: Key }[] = [
  { id: "all", label: "wl.all" },
  { id: "mine", label: "wl.mine" },
  { id: "blocked", label: "wl.blocked_view" },
  { id: "week", label: "wl.week" },
];
export const asChip = (v: string | null | undefined): Chip | null =>
  v === "all" || v === "mine" || v === "blocked" || v === "week" ? v : null;

/** The date the person expects the item for: its own, else that of its milestone (`YYYY-MM-DD`). */
export const dueOf = (i: BacklogItem, ms?: BacklogMilestone): string | null =>
  i.fields.due || ms?.due || null;

const WEEK_MS = 7 * 86_400_000;

/** Due within a week or late, or delivered within a week: what the "This week" view keeps. */
export function thisWeek(i: BacklogItem, ms: BacklogMilestone | undefined, now: number): boolean {
  if (i.status === "proposed") return false;
  if (i.status === "done") return i.done_at !== null && now - i.done_at * 1000 < WEEK_MS;
  const due = dueOf(i, ms);
  return due !== null && Date.parse(due) - now < WEEK_MS;
}

export function inChip(chip: Chip, i: BacklogItem, ms: BacklogMilestone | undefined, now: number): boolean {
  switch (chip) {
    case "mine":
      return i.assignee === "you" && i.status !== "done" && i.status !== "proposed";
    case "blocked":
      return i.status === "blocked";
    case "week":
      return thisWeek(i, ms, now);
    default:
      return true;
  }
}

/** Stopped with a reason for the person to read (a merge taken back, a check that broke): theirs to relaunch. */
export const stoppedForYou = (i: BacklogItem): boolean =>
  i.status === "blocked" && !!i.fields.blocked?.trim();

/**
 * The cards of « À toi »: what waits for a decision of the person, a review, a stop to relaunch or a question the
 * daemon asks on it (`asked`, keyed `project#id`); a card blocked by another stays in its column.
 */
export const decidedByYou = (items: readonly BacklogItem[], asked: ReadonlySet<string>): BacklogItem[] =>
  items.filter((i) => groupOf(i) === "review" || stoppedForYou(i) || asked.has(`${i.project}#${i.id}`));

/** What waits for the person: their own items, what is ready to review, what they block. */
export const needsYou = (i: BacklogItem): boolean => {
  const g = groupOf(i);
  return g === "turn" || g === "review" || (g === "blocked" && i.assignee === "you");
};

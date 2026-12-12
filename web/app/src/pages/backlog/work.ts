import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Key } from "../../i18n";

/** The five columns of the board, by urgency: what the person has to do sits with what is in progress. */
export interface Column {
  id: "doing" | "review" | "blocked" | "todo" | "done";
  label: Key;
  /** The statuses shown, in this order; the first is the one a card dropped here takes. */
  statuses: BacklogStatus[];
  /** The colour of the dot of the title. */
  dot: string;
}

export const COLUMNS: Column[] = [
  { id: "doing", label: "wl.doing", statuses: ["doing"], dot: "run" },
  { id: "review", label: "wl.review", statuses: ["test"], dot: "rev" },
  { id: "blocked", label: "wl.blocked", statuses: ["blocked"], dot: "block" },
  { id: "todo", label: "wl.next", statuses: ["todo"], dot: "next" },
  { id: "done", label: "wl.done", statuses: ["done"], dot: "done" },
];

export const column = (status: BacklogStatus): Column | undefined =>
  COLUMNS.find((c) => c.statuses.includes(status));

/** What waits for the person: the proposals first, then what is ready to test. */
export const decisions = (items: BacklogItem[]): BacklogItem[] => [
  ...items.filter((i) => i.status === "proposed"),
  ...items.filter((i) => i.status === "test"),
];

export type View = "list" | "board" | "timeline" | "graph";
export const VIEWS: { id: View; label: Key }[] = [
  { id: "list", label: "wk.list" },
  { id: "board", label: "wk.board" },
  { id: "timeline", label: "wk.timeline" },
  { id: "graph", label: "wk.graph" },
];

export const asView = (v: string | null | undefined): View | null =>
  v === "list" || v === "board" || v === "timeline" || v === "graph" ? v : null;

/** What the `v` of the address names: a layout, or one of the two screens that are not a layout. */
export type Screen = View | "milestones" | "triage";
export const asScreen = (v: string | null | undefined): Screen | null =>
  v === "milestones" || v === "triage" ? v : asView(v);

/** The Delivered column shows the last seven days; the rest is one tap away. */
export const RECENT_S = 7 * 86400;

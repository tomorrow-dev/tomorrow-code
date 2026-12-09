import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Key } from "../../i18n";

/** The three states shown: six stored statuses fold into them; a proposal is a decision, not a column. */
export interface Column {
  id: "todo" | "doing" | "done";
  label: Key;
  /** The statuses shown, in this order; the first is the one a card dropped here takes. */
  statuses: BacklogStatus[];
}

export const COLUMNS: Column[] = [
  { id: "todo", label: "kb.todo", statuses: ["todo"] },
  { id: "doing", label: "kb.doing", statuses: ["doing", "blocked", "test"] },
  { id: "done", label: "kb.done", statuses: ["done"] },
];

export const column = (status: BacklogStatus): Column | undefined =>
  COLUMNS.find((c) => c.statuses.includes(status));

/** What waits for the person: the proposals first, then what is ready to test. */
export const decisions = (items: BacklogItem[]): BacklogItem[] => [
  ...items.filter((i) => i.status === "proposed"),
  ...items.filter((i) => i.status === "test"),
];

export type View = "list" | "board" | "timeline";
export const VIEWS: { id: View; label: Key }[] = [
  { id: "list", label: "wk.list" },
  { id: "board", label: "wk.board" },
  { id: "timeline", label: "wk.timeline" },
];

export const asView = (v: string | null | undefined): View | null =>
  v === "list" || v === "board" || v === "timeline" ? v : null;

/** The Finished column shows the last seven days; the rest is one tap away. */
export const RECENT_S = 7 * 86400;

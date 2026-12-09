import { createSignal } from "solid-js";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";

/** What a key does on the page of the work. */
export type KeyAction =
  | "next"
  | "prev"
  | "left"
  | "right"
  | "down"
  | "up"
  | "open"
  | "mark"
  | "edit"
  | "create"
  | "filter"
  | "view"
  | "todo"
  | "doing"
  | "done"
  | "accept"
  | "later"
  | "reject"
  | "merge"
  | "clear";

const PLAIN: Record<string, KeyAction> = {
  j: "next",
  k: "prev",
  ArrowDown: "next",
  ArrowUp: "prev",
  ArrowLeft: "left",
  ArrowRight: "right",
  Enter: "open",
  x: "mark",
  e: "edit",
  c: "create",
  "/": "filter",
  v: "view",
  "1": "todo",
  "2": "doing",
  "3": "done",
  a: "accept",
  l: "later",
  r: "reject",
  m: "merge",
  Escape: "clear",
};

/** The action of a key, none when it is not one of the page: a modifier other than Shift never is. */
export function keyAction(
  e: Pick<KeyboardEvent, "key" | "shiftKey" | "ctrlKey" | "metaKey" | "altKey">,
): KeyAction | null {
  if (e.ctrlKey || e.metaKey || e.altKey) return null;
  if (e.shiftKey && (e.key === "J" || e.key === "K")) return e.key === "J" ? "down" : "up";
  if (e.shiftKey && e.key !== "/" && e.key.length === 1) return null;
  return PLAIN[e.key] ?? null;
}

/** Whether the keys are typed text: no shortcut acts in a field. */
export const typing = (el: EventTarget | null): boolean => {
  const node = el as Partial<HTMLElement> | null;
  return (
    !!node &&
    (node.isContentEditable === true || ["INPUT", "TEXTAREA", "SELECT"].includes(node.tagName ?? ""))
  );
};

/** Whether a dialog or the palette covers the page: the keys are theirs. */
export const covered = (): boolean => document.querySelector(".scrim:not([hidden])") !== null;

/** The status a number key gives. */
export const STATE_OF: Partial<Record<KeyAction, BacklogStatus>> = {
  todo: "todo",
  doing: "doing",
  done: "done",
};

/** A sentence the palette hands over to the bar "Dis-moi". */
export const [tellAsked, setTellAsked] = createSignal<string | null>(null);

/** What the palette asks of the work page: one of its keys. `n` tells two identical asks apart. */
export const [workAsked, setWorkAsked] = createSignal<{ action: KeyAction; n: number } | null>(null);
let asks = 0;
export const askWork = (action: KeyAction): void => {
  setWorkAsked({ action, n: ++asks });
};

const words = (title: string): Set<string> =>
  new Set(
    title
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .toLowerCase()
      .split(/[^\p{L}\p{N}]+/u)
      .filter((w) => w.length > 1),
  );

/** The other items of the project whose title shares 60 % of its words with `item`, the closest first (as `tmrw_work::duplicates`). */
export function duplicates(item: BacklogItem, others: BacklogItem[]): BacklogItem[] {
  const mine = words(item.title);
  return others
    .filter((o) => o.id !== item.id && o.project === item.project)
    .map((o) => {
      const theirs = words(o.title);
      const shorter = Math.min(mine.size, theirs.size);
      const shared = [...mine].filter((w) => theirs.has(w)).length;
      return { o, share: shorter === 0 ? 0 : shared / shorter };
    })
    .filter((m) => m.share >= 0.6)
    .sort((a, b) => b.share - a.share)
    .map((m) => m.o);
}

/** The last ask of the palette the page has run: an ask made before the page opened still runs, once. */
export const handled = { n: 0 };

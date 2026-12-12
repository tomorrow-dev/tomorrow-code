import type { BacklogItem } from "../../gen/BacklogItem";

/** Why the engine stopped the item, in its words: its `blocked` field, or `why` once back to do; empty without one. */
export function blockedWhy(item: BacklogItem): string {
  if (item.status === "blocked") return item.fields.blocked?.trim() ?? "";
  if (item.status === "todo") return item.fields.why?.trim() ?? "";
  return "";
}

/** The titles of the items `item` comes after that are not delivered yet, among those `all` holds. */
export function waitsFor(item: BacklogItem, all: BacklogItem[]): string[] {
  return item.after
    .map((id) => all.find((i) => i.id === id))
    .filter((i): i is BacklogItem => !!i && i.status !== "done")
    .map((i) => i.title);
}

import type { BacklogItem } from "../../gen/BacklogItem";
import type { Key } from "../../i18n";
import { groupOf } from "./rows";

/** One sentence of "What's happened": a text key, its values, and when. */
export interface Line {
  key: Key;
  vars: Record<string, string>;
  /** Unix seconds; 0 when the line has no date of its own. */
  at: number;
}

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

/**
 * What happened to an item, in plain sentences, newest first: what the assistant proved, what it shipped, what holds it
 * back, then where it stands. Never a tool name.
 */
export function story(item: BacklogItem, all: BacklogItem[]): Line[] {
  const out: Line[] = [];
  const at = item.updated_at;
  const waits = waitsFor(item, all);
  if (item.status === "blocked" && waits.length > 0)
    out.push({ key: "wi.waits", vars: { what: waits.join(", ") }, at });
  if (item.proof?.summary) out.push({ key: "wi.said", vars: { text: item.proof.summary }, at });
  for (const c of item.criteria.filter((c) => c.proof !== null))
    out.push({ key: "wi.checked", vars: { text: c.text }, at });
  if (item.links.some((l) => l.kind === "pr")) out.push({ key: "wi.changes", vars: {}, at });
  if (item.links.some((l) => l.kind === "preview")) out.push({ key: "wi.preview", vars: {}, at });
  const why = blockedWhy(item);
  if (why)
    out.push({ key: item.status === "blocked" ? "wi.blocked_why" : "wi.stopped_why", vars: { why }, at });
  else out.push({ key: `wi.at_${groupOf(item)}` as Key, vars: {}, at });
  return out;
}

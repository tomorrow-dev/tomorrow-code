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

/** Why the engine blocked the item, in its words: the last `Blocked:` line of the body; empty without one. */
export function blockedWhy(item: BacklogItem): string {
  if (item.status !== "blocked") return "";
  const lines = (item.body ?? "").split("\n").filter((l) => l.startsWith("Blocked: "));
  return lines.at(-1)?.slice("Blocked: ".length).trim() ?? "";
}

/**
 * What happened to an item, in plain sentences, newest first: what the assistant proved, what it shipped, what holds it
 * back, then where it stands. Never a tool name.
 */
export function story(item: BacklogItem, all: BacklogItem[]): Line[] {
  const out: Line[] = [];
  const at = item.updated_at;
  const waits = item.after
    .map((id) => all.find((i) => i.id === id))
    .filter((i): i is BacklogItem => !!i && i.status !== "done")
    .map((i) => i.title);
  if (item.status === "blocked" && waits.length > 0)
    out.push({ key: "wi.waits", vars: { what: waits.join(", ") }, at });
  if (item.proof?.summary) out.push({ key: "wi.said", vars: { text: item.proof.summary }, at });
  for (const c of item.criteria.filter((c) => c.proof !== null))
    out.push({ key: "wi.checked", vars: { text: c.text }, at });
  if (item.links.some((l) => l.kind === "pr")) out.push({ key: "wi.changes", vars: {}, at });
  if (item.links.some((l) => l.kind === "preview")) out.push({ key: "wi.preview", vars: {}, at });
  const why = blockedWhy(item);
  if (why) out.push({ key: "wi.blocked_why", vars: { why }, at });
  else out.push({ key: `wi.at_${groupOf(item)}` as Key, vars: {}, at });
  return out;
}

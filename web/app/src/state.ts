import type { Change } from "./gen/Change";
import type { Delta } from "./gen/Delta";
import type { Snapshot } from "./gen/Snapshot";

type Keyed = { id: string };
type Bag = Record<string | number, unknown>;

/** The fields that tell what an object is: one that changes them is another object, not an edit. */
const KINDS = ["id", "kind", "block", "t", "op"];

/**
 * Writes `value` at `owner[key]` field by field, lists by position, so that the objects already
 * there keep their identity and only the leaves that changed react (a streaming block keeps its
 * node in `<For>`). An object whose kind or `id` changed is replaced.
 */
export function put(owner: object, key: string | number, value: unknown): void {
  const o = owner as Bag;
  const cur = o[key] as Bag;
  const v = value as Bag;
  if (
    cur &&
    v &&
    typeof cur === "object" &&
    typeof v === "object" &&
    Array.isArray(cur) === Array.isArray(v) &&
    KINDS.every((k) => cur[k] === v[k])
  ) {
    for (const k in v) put(cur, k, v[k]);
    if (Array.isArray(cur)) cur.length = (v as unknown as unknown[]).length;
    else for (const k in cur) if (!(k in v)) delete cur[k];
  } else if (cur !== value) o[key] = value;
}

function upsert<T extends Keyed>(list: T[], value: T): void {
  const i = list.findIndex((x) => x.id === value.id);
  if (i < 0) list.push(value);
  else put(list, i, value);
}

function remove<T extends Keyed>(list: T[], id: string): void {
  const i = list.findIndex((x) => x.id === id);
  if (i >= 0) list.splice(i, 1);
}

/** Applies one change in place. The caller passes a store draft so that only the touched node reacts. */
export function applyChange(state: Snapshot, change: Change): void {
  switch (change.op) {
    case "decision_upsert":
      upsert(state.decisions, change.value);
      state.decisions.sort((a, b) => b.impact - a.impact);
      break;
    case "decision_remove":
      remove(state.decisions, change.id);
      break;
    case "session_upsert":
      upsert(state.sessions, change.value);
      break;
    case "session_remove":
      remove(state.sessions, change.id);
      break;
    case "objective_upsert":
      upsert(state.objectives, change.value);
      break;
    case "account_upsert":
      upsert(state.accounts, change.value);
      break;
    case "feed_add":
      state.feed.unshift(change.value);
      if (state.feed.length > 200) state.feed.length = 200;
      break;
    case "delivered_add":
      state.delivered.unshift(change.value);
      break;
    case "project_upsert":
      upsert(state.projects, change.value);
      break;
    case "project_remove":
      remove(state.projects, change.id);
      break;
    case "routine_upsert":
      upsert(state.routines, change.value);
      break;
    case "routine_remove":
      remove(state.routines, change.id);
      break;
    case "settings_set":
      put(state, "settings", change.value);
      break;
    case "skills_changed":
    case "sandbox_changed":
    case "backlog_changed":
      break;
  }
}

/** Returns false when a delta does not follow the state: the caller then fetches a new snapshot. */
export function applyDelta(state: Snapshot, delta: Delta): boolean {
  if (delta.seq <= state.seq) return true;
  if (delta.seq !== state.seq + 1) return false;
  applyChange(state, delta.change);
  state.seq = delta.seq;
  return true;
}

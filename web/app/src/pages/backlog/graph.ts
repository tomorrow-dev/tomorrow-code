import type { BacklogItem } from "../../gen/BacklogItem";
import { groupOf } from "./rows";

/** The state a node of the graph shows. */
export type NodeState = "todo" | "doing" | "turn" | "blocked" | "done";

export interface GraphNode {
  item: BacklogItem;
  /** Its column: one more than the deepest item it waits for. */
  depth: number;
  /** The open items it waits for, parent included, within the graph. */
  deps: string[];
  /** The other items of its batch (ADR 0023), within the graph. */
  batch: string[];
  state: NodeState;
  /** Waits, directly or not, on an item for the person or blocked. */
  held: boolean;
  /** Nothing open before it: the pilot can start it alongside the others. */
  ready: boolean;
  critical: boolean;
}

export interface Graph {
  nodes: GraphNode[];
  /** Sum of the estimates along the critical path, in days. */
  criticalDays: number;
}

const stateOf = (i: BacklogItem): NodeState => {
  const g = groupOf(i);
  if (g === "done") return "done";
  if (g === "turn" || g === "review") return "turn";
  if (g === "blocked") return "blocked";
  return g === "doing" ? "doing" : "todo";
};

const daysOf = (i: BacklogItem): number => {
  const d = Number.parseFloat(i.estimate ?? "");
  return Number.isFinite(d) && d > 0 ? d : 1;
};

/** The tickets and what each waits for: open items, and the delivered ones an open item still points to. */
export const buildGraph = (items: BacklogItem[]): Graph => {
  const byId = new Map(items.filter((i) => i.status !== "proposed").map((i) => [i.id, i]));
  const waitsOn = (i: BacklogItem) =>
    [...i.after, ...(i.parent ? [i.parent] : [])].filter((d) => d !== i.id && byId.has(d));
  const kept = new Set<string>();
  for (const i of byId.values()) {
    if (i.status === "done") continue;
    kept.add(i.id);
    for (const d of waitsOn(i)) kept.add(d);
  }
  const list = [...byId.values()].filter((i) => kept.has(i.id));

  const depth = new Map<string, number>();
  const depthOf = (id: string, seen: Set<string>): number => {
    const known = depth.get(id);
    if (known !== undefined) return known;
    if (seen.has(id)) return 0;
    seen.add(id);
    const deps = waitsOn(byId.get(id) as BacklogItem);
    const d = deps.length === 0 ? 0 : 1 + Math.max(...deps.map((x) => depthOf(x, seen)));
    seen.delete(id);
    depth.set(id, d);
    return d;
  };

  const state = new Map(list.map((i) => [i.id, stateOf(i)]));
  const open = (id: string) => state.get(id) !== "done";
  const held = new Map<string, boolean>();
  const heldOf = (id: string, seen: Set<string>): boolean => {
    const known = held.get(id);
    if (known !== undefined) return known;
    if (seen.has(id)) return false;
    seen.add(id);
    const h = waitsOn(byId.get(id) as BacklogItem).some(
      (d) => open(d) && (state.get(d) === "turn" || state.get(d) === "blocked" || heldOf(d, seen)),
    );
    held.set(id, h);
    return h;
  };

  /** The longest chain of open work, in estimated days, ending at each item. */
  const chain = new Map<string, { days: number; prev: string | null }>();
  const chainOf = (id: string, seen: Set<string>): number => {
    const known = chain.get(id);
    if (known) return known.days;
    const i = byId.get(id) as BacklogItem;
    const own = open(id) ? daysOf(i) : 0;
    if (seen.has(id)) return own;
    seen.add(id);
    let prev: string | null = null;
    let best = 0;
    for (const d of waitsOn(i)) {
      const c = chainOf(d, seen);
      if (c > best) [best, prev] = [c, d];
    }
    seen.delete(id);
    chain.set(id, { days: own + best, prev });
    return own + best;
  };

  let end: string | null = null;
  let criticalDays = 0;
  for (const i of list) {
    const c = chainOf(i.id, new Set());
    if (open(i.id) && c > criticalDays) [criticalDays, end] = [c, i.id];
  }
  const critical = new Set<string>();
  for (let at = end; at && open(at) && !critical.has(at); at = chain.get(at)?.prev ?? null) critical.add(at);

  const nodes = list.map((i) => {
    const deps = waitsOn(i);
    const s = state.get(i.id) as NodeState;
    return {
      item: i,
      depth: depthOf(i.id, new Set()),
      deps,
      batch: i.batch.filter((b) => b !== i.id && kept.has(b)),
      state: s,
      held: s !== "done" && heldOf(i.id, new Set()),
      ready: s === "todo" && i.assignee !== "you" && deps.every((d) => !open(d)),
      critical: critical.has(i.id),
    };
  });
  nodes.sort((a, b) => a.depth - b.depth || (a.item.rank < b.item.rank ? -1 : 1));
  return { nodes, criticalDays };
};

/** The phone's list: each item under the first item it waits for, depth first. */
export const indented = (g: Graph): { node: GraphNode; level: number }[] => {
  const byId = new Map(g.nodes.map((n) => [n.item.id, n]));
  const children = new Map<string, GraphNode[]>();
  const roots: GraphNode[] = [];
  for (const n of g.nodes) {
    const p = n.deps.find((d) => byId.has(d));
    if (p) children.set(p, [...(children.get(p) ?? []), n]);
    else roots.push(n);
  }
  const out: { node: GraphNode; level: number }[] = [];
  const seen = new Set<string>();
  const walk = (n: GraphNode, level: number) => {
    if (seen.has(n.item.id)) return;
    seen.add(n.item.id);
    out.push({ node: n, level });
    for (const c of children.get(n.item.id) ?? []) walk(c, level + 1);
  };
  for (const r of roots) walk(r, 0);
  for (const n of g.nodes) walk(n, 0);
  return out;
};

import type { BacklogHorizon } from "../../gen/BacklogHorizon";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";

/** A milestone with the optional tracked fields (`start`, `after`) the daemon adds. */
export type Dated = BacklogMilestone & { start?: string | null; after?: string[] };

export interface Span {
  m: Dated;
  /** Days from today; negative is the past. */
  from: number;
  to: number;
}

export interface Arrow {
  from: string;
  to: string;
  /** The successor starts before the predecessor ends. */
  backwards: boolean;
}

const DAY_MS = 86_400_000;
const day = (iso: string, today: number) => Math.round((Date.parse(`${iso}T12:00:00`) - today) / DAY_MS);

/** Horizon columns used when a milestone has no date: where it starts and how long it is. */
const HORIZON: Record<BacklogHorizon, { from: number; len: number }> = {
  now: { from: 0, len: 30 },
  next: { from: 30, len: 30 },
  later: { from: 60, len: 60 },
};

/** The bar of a milestone: from `start`, to `due`, else `start + appetite`, else the end of its horizon column. */
export function spanOf(m: Dated, today: number): Span {
  const h = HORIZON[m.horizon];
  const from = m.start ? day(m.start, today) : h.from;
  const to = m.due ? day(m.due, today) : m.appetite_days !== null ? from + m.appetite_days : h.from + h.len;
  return { m, from, to: Math.max(to, from + 1) };
}

/** One arrow per `after` link between two milestones that are both shown. */
export function arrows(spans: Span[]): Arrow[] {
  const by = new Map(spans.map((s) => [s.m.id, s]));
  return spans.flatMap((s) =>
    (s.m.after ?? []).flatMap((id) => {
      const pred = by.get(id);
      return pred ? [{ from: id, to: s.m.id, backwards: s.from < pred.to }] : [];
    }),
  );
}

export interface Node {
  id: string;
  after: string[];
  /** Remaining work, in days. */
  weight: number;
}

/** The longest path of the `after` graph, weighted by the remaining work; a cycle is cut where it closes. */
export function criticalPath(nodes: Node[]): string[] {
  const by = new Map(nodes.map((n) => [n.id, n]));
  const best = new Map<string, { len: number; via: string | null }>();
  const walking = new Set<string>();
  const visit = (id: string): { len: number; via: string | null } => {
    const known = best.get(id);
    if (known) return known;
    const node = by.get(id) as Node;
    walking.add(id);
    let via: string | null = null;
    let top = 0;
    for (const p of node.after) {
      if (!by.has(p) || walking.has(p)) continue;
      const len = visit(p).len;
      if (len > top) {
        top = len;
        via = p;
      }
    }
    walking.delete(id);
    const out = { len: top + node.weight, via };
    best.set(id, out);
    return out;
  };
  let end: string | null = null;
  let longest = -1;
  for (const n of nodes) {
    const len = visit(n.id).len;
    if (len > longest) {
      longest = len;
      end = n.id;
    }
  }
  const path: string[] = [];
  for (let at = end; at !== null; at = best.get(at)?.via ?? null) path.unshift(at);
  return path;
}

/** Remaining days of a milestone: its length scaled by what is not done yet. */
export const remaining = (s: Span): number =>
  Math.max(0, (s.to - s.from) * (s.m.total ? 1 - s.m.done / s.m.total : 1));

export const ZOOMS = { week: 18, month: 6, quarter: 2 } as const;
export type Zoom = keyof typeof ZOOMS;

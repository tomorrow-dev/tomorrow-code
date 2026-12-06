import type { ContextCache } from "../../gen/ContextCache";

/** The share of the input tokens the cache served, in percent; `null` before any call. */
export function cacheHit(c: ContextCache): number | null {
  const total = c.read_k + c.written_k + c.input_k;
  return total ? Math.round((c.read_k * 100) / total) : null;
}

/** The causes of the misses, most frequent first: `first_turn ×2 · ttl_expired`. */
export const missLine = (c: ContextCache): string =>
  [...c.misses]
    .sort((a, b) => b.count - a.count)
    .map((m) => (m.count > 1 ? `${m.cause} ×${m.count}` : m.cause))
    .join(" · ");

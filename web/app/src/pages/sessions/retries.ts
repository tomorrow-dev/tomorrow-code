/** What a retry needs from a session: its step (project, ticket, title), its state and when it started. */
type Run = {
  id: string;
  project: string;
  ticket: string | null;
  title: string;
  state: string;
  started_at: number;
};

const stepOf = (s: Run) => `${s.project}\u0000${s.ticket ?? ""}\u0000${s.title}`;

/**
 * A failed session that a later session of the same step took over is one of its retries: it leaves the list, and the
 * session that took over counts it. Returns the hidden ids and, per kept id, how many times its step was retried.
 */
export function retries(sessions: readonly Run[]): { hidden: Set<string>; count: Map<string, number> } {
  const latest = new Map<string, Run>();
  for (const s of sessions) {
    const key = stepOf(s);
    const seen = latest.get(key);
    if (!seen || s.started_at > seen.started_at) latest.set(key, s);
  }
  const hidden = new Set<string>();
  const count = new Map<string, number>();
  for (const s of sessions) {
    const last = latest.get(stepOf(s));
    if (!last || last.id === s.id || s.state !== "failed" || !s.title) continue;
    hidden.add(s.id);
    count.set(last.id, (count.get(last.id) ?? 0) + 1);
  }
  return { hidden, count };
}

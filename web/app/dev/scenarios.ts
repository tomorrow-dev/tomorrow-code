import { readFileSync } from "node:fs";
import type { Decision } from "../src/gen/Decision.ts";
import type { Lever } from "../src/gen/Lever.ts";
import type { Session } from "../src/gen/Session.ts";
import type { Snapshot } from "../src/gen/Snapshot.ts";
import type { Ticket } from "../src/gen/Ticket.ts";

export type Scenario = "default" | "load" | "empty" | "extreme";

/** Fixture of the default scenario: timestamps are offsets in seconds from "now", rebased on load. */
const fixture = JSON.parse(
  readFileSync(new URL("./fixtures/default.json", import.meta.url), "utf8"),
) as Snapshot;

const add = (now: number, t: number | null): number | null => (t === null ? null : now + t);

function rebase(s: Snapshot, now: number): Snapshot {
  const out = structuredClone(s);
  for (const d of out.decisions) d.created_at += now;
  for (const x of out.sessions) {
    x.started_at += now;
    x.ended_at = add(now, x.ended_at);
    for (const g of x.segments) {
      g.from += now;
      g.to = add(now, g.to);
    }
  }
  for (const p of out.projects) p.synced_at = add(now, p.synced_at);
  for (const o of out.objectives) {
    o.started_at += now;
    o.due += now;
    o.forecast = add(now, o.forecast);
  }
  for (const a of out.accounts) {
    if (a.usage.kind === "subscription") {
      a.usage.window_5h_resets_at += now;
      a.usage.window_7d_resets_at += now;
    }
  }
  for (const c of out.capacity) c.day += now;
  for (const f of out.feed) f.at += now;
  for (const d of out.delivered) d.at += now;
  for (const p of out.periods) {
    p.from += now;
    p.to += now;
  }
  return out;
}

const now = () => Math.floor(Date.now() / 1000);

/** Tickets and levers of the objective pages (fixture, not part of the snapshot). */
export const extra = JSON.parse(readFileSync(new URL("./fixtures/extra.json", import.meta.url), "utf8")) as {
  tickets: Ticket[];
  levers: Record<string, Lever[]>;
};

/** A decision or session of the stream, derived from the fixture ones. */
export function makeDecision(i: number): Decision {
  const base = rebase(fixture, now()).decisions;
  const d = structuredClone(base[i % base.length] as Decision);
  return { ...d, id: `d${i}`, title: `${d.title} (${i})`, impact: 1000 - i, created_at: now() };
}

export function makeSession(i: number): Session {
  const base = rebase(fixture, now()).sessions;
  const s = structuredClone(base[i % base.length] as Session);
  return { ...s, id: `s${i}`, title: `${s.title} (${i})`, started_at: now() - (i % 40) * 60 };
}

export function snapshot(scenario: Scenario, seq: number): Snapshot {
  const base = rebase(fixture, now());
  base.seq = seq;
  if (scenario === "empty")
    return { ...base, projects: [], decisions: [], sessions: [], objectives: [], feed: [], delivered: [] };
  if (scenario === "load") {
    return {
      ...base,
      decisions: Array.from({ length: 145 }, (_, i) => makeDecision(i)),
      sessions: [...base.sessions, ...Array.from({ length: 106 }, (_, i) => makeSession(i + 100))],
    };
  }
  if (scenario === "extreme") return extreme(base);
  return base;
}

/** Texts no layout expects: one word of 2 000 characters, a deep path, a URL, inline code, nothing. */
const EXTREMES = [
  "x".repeat(2000),
  `/home/someone/${"very-deep-directory/".repeat(40)}file.rs`,
  `https://example.com/${"segment/".repeat(60)}?q=${"y".repeat(200)}`,
  `Run \`cargo test -p ${"tmrw-".repeat(60)}core\` then \`${"z".repeat(300)}\``,
  "",
];

/** The default snapshot, its free texts replaced by the extreme ones and its numbers set to zero. */
function extreme(base: Snapshot): Snapshot {
  const out = structuredClone(base);
  const pick = (i: number) => EXTREMES[i % EXTREMES.length] as string;
  out.decisions = out.decisions.map((d, i) => ({
    ...d,
    title: pick(i) || pick(i + 1),
    context: pick(i + 1),
    impact_label: "",
    estimate_secs: 0,
    action: pick(i + 2),
    recommended: pick(i + 3),
  }));
  out.sessions = out.sessions.map((x, i) => ({
    ...x,
    title: pick(i) || pick(i + 1),
    branch: pick(i + 1),
    status: pick(i + 2),
    ticket: pick(i + 3),
  }));
  out.projects = out.projects.map((p, i) => ({
    ...p,
    path: pick(i + 1),
    branch: pick(i),
    repo: pick(i + 2),
  }));
  out.objectives = out.objectives.map((o, i) => ({ ...o, name: pick(i) || pick(i + 1) }));
  out.hosts = out.hosts.map((h, i) => ({ ...h, detail: pick(i + 1) }));
  out.feed = out.feed.map((f, i) => ({ ...f, text: pick(i) }));
  out.delivered = out.delivered.map((d, i) => ({ ...d, title: pick(i) || pick(i + 1) }));
  return out;
}

/** The free texts a page shows, by field name: the ones `extremize` replaces. */
const TEXT_KEYS = new Set([
  "title",
  "summary",
  "text",
  "what",
  "body",
  "command",
  "excerpt",
  "branch",
  "path",
  "worktree",
  "ticket",
  "author",
  "changes",
  "pins",
  "labels",
  "detail",
]);

/** Any payload of the fake daemon (session detail, tickets, PRs, delivery), its free texts made extreme. */
export function extremize<T>(value: T): T {
  let n = 0;
  const walk = (v: unknown, key?: string): unknown => {
    if (typeof v === "string") return key && TEXT_KEYS.has(key) ? EXTREMES[n++ % EXTREMES.length] : v;
    if (Array.isArray(v)) return v.map((x) => walk(x, key));
    if (v && typeof v === "object")
      return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, walk(x, k)]));
    return v;
  };
  return walk(value) as T;
}

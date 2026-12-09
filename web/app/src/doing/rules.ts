import type { Doing } from "../gen/Doing";
import type { Session } from "../gen/Session";

/** What an agent is doing, in the few words a person uses; deduced from its last tool call, with no model. */
export type Phase =
  | "starting"
  | "thinking"
  | "reading"
  | "writing"
  | "testing"
  | "building"
  | "saving"
  | "delegating"
  | "working"
  | "waiting"
  | "idle"
  | "queued"
  | "paused"
  | "done"
  | "failed";

/** Before it called a first tool, a session that just opened is still starting. */
const STARTING_SECS = 20;

const TESTS = /\b(tests?|vitest|jest|pytest|nextest|mocha|playwright|e2e|lint|clippy|biome|fmt)\b/i;
const BUILDS =
  /\b(build|compile|tsc|make|cargo (check|build)|vite|webpack|pnpm (install|i)|npm (install|i))\b/i;
const SAVES = /\bgit (commit|push|merge|rebase)\b/i;

/** The phase of one tool call: reads and searches read, edits write, a command is a test, a build, a save or plain work. */
export function phaseOfDoing(d: Doing): Phase {
  switch (d.kind) {
    case "reasoning":
      return "thinking";
    case "read":
    case "grep":
      return "reading";
    case "edit":
      return "writing";
    case "bash":
      if (SAVES.test(d.target)) return "saving";
      if (TESTS.test(d.target)) return "testing";
      if (BUILDS.test(d.target)) return "building";
      return "working";
    case "other":
      return /^[\w-]+: /.test(d.target) ? "delegating" : "working";
  }
}

/** The phase of a session at `now` (seconds): its state first, then the last thing it did. */
export function phaseOf(s: Pick<Session, "state" | "started_at" | "doing">, now: number): Phase {
  switch (s.state) {
    case "working":
      if (s.doing) return phaseOfDoing(s.doing);
      return now - s.started_at < STARTING_SECS ? "starting" : "thinking";
    case "waiting":
      return "waiting";
    case "queued":
      return "queued";
    case "paused":
      return "paused";
    case "idle":
      return "idle";
    case "done":
      return "done";
    case "failed":
      return "failed";
  }
}

/** A session an agent works on right now. */
export const isWorking = (s: Pick<Session, "state">): boolean => s.state === "working";

/** The id of the item a ticket (`tracked:<root>#item:<id>`) names. */
export function itemOfTicket(ticket: string | null | undefined): string | null {
  const at = ticket?.lastIndexOf("#item:") ?? -1;
  return ticket && at >= 0 ? ticket.slice(at + 6) : null;
}

/** The sessions at work for an item of a project. */
export const workingOn = (sessions: Session[], project: string, item: string): Session[] =>
  sessions.filter((s) => isWorking(s) && s.project === project && itemOfTicket(s.ticket) === item);

/** "40 s", "2 min", "1 h 05": a live duration that starts in seconds. */
export function live(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min`;
  const rest = m % 60;
  return rest ? `${Math.floor(m / 60)} h ${String(rest).padStart(2, "0")}` : `${m / 60} h`;
}

/** A title that is only the id of the session (`c249432f`), as a session of the background is named by default. */
const RAW_ID = /^[0-9a-f]{6,}(-[0-9a-f]{4,}){0,4}$/i;

/** The title of a session: its own, else the title of its item (a session of the background carries none), never an id. */
export function sessionTitle(
  s: Pick<Session, "title" | "ticket" | "project">,
  items: { id: string; project: string; title: string }[],
  untitled: string,
): string {
  const own = s.title.trim();
  if (own && !RAW_ID.test(own)) return own;
  const id = itemOfTicket(s.ticket);
  return items.find((i) => i.id === id && i.project === s.project)?.title || untitled;
}

import type { BacklogItem } from "../gen/BacklogItem";
import type { BacklogStep } from "../gen/BacklogStep";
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

/** The prefix of a Conventional Commit (`style(da): `), which names the change for git, not for the person. */
const COMMIT_PREFIX =
  /^(?:feat|fix|style|refactor|docs|test|tests|chore|perf|build|ci|revert)(?:\([^)]*\))?!?:\s*/i;

/**
 * The title of a step as a person reads it: the first line of its card that says something, never its headings
 * (`# Task`, `## Files`) nor the prefix of its commit; empty when the card says nothing.
 */
export function stepTitle(title: string): string {
  const line =
    title
      .split("\n")
      .map((l) => l.trim())
      .find((l) => l !== "" && !l.startsWith("#")) ?? "";
  const plain = line.replace(COMMIT_PREFIX, "").trim();
  return plain.charAt(0).toUpperCase() + plain.slice(1);
}

/** The name the pilot gives the session of a step: « Titre de l'élément… · 1/3 : style(da): … ». */
const STEP_NAME = /^(?:(.+?) · )?(\d+)\/(\d+) : (.*)$/s;

/** The item, the step and its title that the name of a session of the pilot holds; `null` for any other name. */
export function stepName(title: string): { item: string; n: number; of: number; step: string } | null {
  const m = STEP_NAME.exec(title.trim());
  return m ? { item: m[1] ?? "", n: Number(m[2]), of: Number(m[3]), step: stepTitle(m[4] ?? "") } : null;
}

/**
 * The one counter of the steps of an item, the same on its card, its sheet, the graph and the home page: the steps
 * merged of the steps planned, and those dropped when it closed without them; `null` before the pilot plans any.
 */
export function stepCount(i: BacklogItem): { done: number; of: number; dropped: number } | null {
  if (i.steps.length === 0) return null;
  const done = i.steps.filter((s) => s.state === "done").length;
  return { done, of: i.steps.length, dropped: i.status === "done" ? i.steps.length - done : 0 };
}

/** A step its item closed without: it will not run again, whatever its last state. */
export const stepDropped = (i: BacklogItem, s: BacklogStep): boolean =>
  i.status === "done" && s.state !== "done";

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

/** A title that names nothing: a model's excuse for lacking a first message, or the pilot's inner name of a step. */
const JUNK =
  /^(?:i'?m ready to help|i am ready to help|i don'?t see|sorry|hello|je suis prêt|désolé|supervision of node\b|node \d+$)/i;

/** The title of a session: its own, else the title of its item (a session of the background carries none), never an id. */
export function sessionTitle(
  s: Pick<Session, "title" | "ticket" | "project">,
  items: { id: string; project: string; title: string }[],
  untitled: string,
): string {
  const own = s.title.trim();
  if (own && !RAW_ID.test(own) && !JUNK.test(own)) return own;
  const id = itemOfTicket(s.ticket);
  return items.find((i) => i.id === id && i.project === s.project)?.title || untitled;
}

/** Claude Code's verbs, for the wait of a turn. */
const VERBS_EN = [
  "Accomplishing",
  "Actioning",
  "Actualizing",
  "Baking",
  "Brewing",
  "Calculating",
  "Cerebrating",
  "Churning",
  "Clauding",
  "Coalescing",
  "Cogitating",
  "Computing",
  "Conjuring",
  "Considering",
  "Cooking",
  "Crafting",
  "Creating",
  "Crunching",
  "Deliberating",
  "Determining",
  "Doing",
  "Effecting",
  "Finagling",
  "Forging",
  "Forming",
  "Mulling",
  "Mustering",
  "Musing",
  "Noodling",
  "Percolating",
  "Pondering",
  "Processing",
  "Puttering",
  "Reticulating",
  "Ruminating",
  "Schlepping",
  "Shucking",
  "Simmering",
  "Smooshing",
  "Spinning",
  "Stewing",
  "Synthesizing",
  "Thinking",
  "Transmuting",
  "Vibing",
  "Working",
];

/** The same playful wait in French, as the terminal says it. */
const VERBS_FR = [
  "Bidouillage",
  "Bricolage",
  "Brassage",
  "Cogitation",
  "Concoction",
  "Cuisson",
  "Décorticage",
  "Délibération",
  "Distillation",
  "Échafaudage",
  "Élucubration",
  "Fermentation",
  "Fignolage",
  "Forgeage",
  "Gambergeage",
  "Infusion",
  "Macération",
  "Maturation",
  "Méditation",
  "Mijotage",
  "Mitonnage",
  "Moulinage",
  "Ourdissage",
  "Pétrissage",
  "Peaufinage",
  "Percolation",
  "Pianotage",
  "Raffinage",
  "Remue-méninges",
  "Rêvasserie",
  "Rumination",
  "Ruminage",
  "Sculptage",
  "Tambouillage",
  "Tergiversation",
  "Tissage",
  "Torréfaction",
  "Touillage",
  "Tricotage",
  "Turbinage",
];

const gcd = (a: number, b: number): number => (b === 0 ? a : gcd(b, a % b));

/** The verb of step `step` of the turn begun at `seed`: another at each step, never the one before. */
export function verbOf(seed: number, step: number, fr: boolean): string {
  const verbs = fr ? VERBS_FR : VERBS_EN;
  const len = verbs.length;
  let stride = Math.floor(len / 2) + 1;
  while (gcd(stride, len) !== 1) stride++;
  return verbs[(Math.abs(seed) + step * stride) % len] ?? "";
}

/** `950`, `2.1k`, `12k`, `1.2M`. */
export function compact(count: number): string {
  const short = (value: number, unit: string) =>
    `${(value < 10 ? value.toFixed(1) : value.toFixed(0)).replace(/\.0$/, "")}${unit}`;
  if (count < 1000) return String(count);
  if (count < 1_000_000) return short(count / 1000, "k");
  return short(count / 1_000_000, "M");
}

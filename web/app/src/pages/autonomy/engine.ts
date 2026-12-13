import { isWorking, itemOfTicket } from "../../doing/rules";
import type { AutonomyStop } from "../../gen/AutonomyStop";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Pilot } from "../../gen/Pilot";
import type { Session } from "../../gen/Session";
import { type Key, t } from "../../i18n";
import { groupOf } from "../backlog/rows";

/** The six steps an item goes through, from the file it waits in to the delivery. */
export const STAGES = ["todo", "questions", "building", "checking", "review", "done"] as const;
export type Stage = (typeof STAGES)[number];

/** What an item is doing at its step: an assistant works on it, the person is expected, it is stuck, or it queues. */
export type Status = "run" | "wait" | "blocked" | "queued" | "done";

export interface Row {
  item: BacklogItem;
  stage: Stage;
  status: Status;
  /** The work of the item, the latest first: the one that leads it, then its linked work. */
  work: Session[];
}

/** The step of an item: what the backlog says, and whether its criteria all hold. */
export function stageOf(item: BacklogItem): Stage {
  if (item.status === "done") return "done";
  // As in Work: to validate only once every step is merged and every criterion proved, checked before.
  if (item.status === "test") return groupOf(item) === "review" ? "review" : "checking";
  if (item.assignee === "you") return "questions";
  if (item.status === "todo" || item.status === "proposed") return "todo";
  const proven = item.criteria.length > 0 && item.criteria.every((c) => c.proof !== null);
  return proven ? "checking" : "building";
}

/** The pipeline: the items that are real work (ideas wait in Work), each with its step, status and sessions. */
export function rowsOf(items: BacklogItem[], sessions: Session[]): Row[] {
  return items
    .filter((i) => i.status !== "proposed")
    .map((item) => {
      const work = sessions
        .filter((s) => s.project === item.project && itemOfTicket(s.ticket) === item.id)
        .sort((a, b) => b.started_at - a.started_at);
      const stage = stageOf(item);
      const status: Status =
        stage === "done"
          ? "done"
          : item.status === "blocked"
            ? "blocked"
            : work.some(isWorking)
              ? "run"
              : stage === "questions" || stage === "review"
                ? "wait"
                : "queued";
      return { item, stage, status, work };
    });
}

export type EngineState =
  | "running"
  | "waiting"
  | "blocked"
  | "paused"
  | "quota"
  | "ready"
  | "empty"
  | "offline";

export interface Engine {
  state: EngineState;
  /** Items at work. */
  working: number;
  /** Items that wait their turn. */
  queued: number;
  /** The title of the next item of the queue. */
  next: string | null;
  /** The title the stop speaks of (an item that keeps failing). */
  detail: string | null;
}

/** What the engine does now, in one state: the person's pause first, then what stopped it, then what runs. */
export function engineOf(
  rows: Row[],
  pilot: Pilot,
  stop: AutonomyStop | null,
  offline: boolean,
  working: number,
): Engine {
  const open = rows.filter((r) => r.stage !== "done");
  const queue = open.filter((r) => r.stage === "todo");
  const base = {
    working,
    queued: queue.length,
    next: queue[0]?.item.title ?? null,
    detail: stop?.detail ?? null,
  };
  if (offline) return { ...base, state: "offline" };
  if (pilot === "off") return { ...base, state: "paused" };
  if (stop?.kind === "quota") return { ...base, state: "quota" };
  // A question stops what starts, not what runs: while items are at work, the engine works.
  if ((stop?.kind === "question" || stop?.kind === "irreversible") && working === 0)
    return { ...base, state: "waiting" };
  if (stop?.kind === "question" || stop?.kind === "irreversible") return { ...base, state: "running" };
  if (stop) return { ...base, state: "blocked" };
  if (open.length === 0) return { ...base, state: "empty" };
  return { ...base, state: working > 0 ? "running" : "ready" };
}

/** The reasons the pilot gives in its words (`daemon/pilot.rs`), each said in the person's: a key and its places. */
const REASONS: [RegExp, Key][] = [
  [/^every place of the project is taken/, "pace.full"],
  [/^the limit of items in progress is reached/, "pace.wip"],
  [/^no open item: (.+) waits for (.+), not delivered/, "pace.waits_on"],
  [/^no open item/, "pace.nothing"],
  [/^its open items are already in flight/, "pace.in_flight"],
  [/^the next items name an item or a file already in flight/, "pace.overlap"],
  [/^an item that failed starts again after a pause/, "pace.retry"],
  [/^its backlog cannot be read/, "pace.unreadable"],
  [/^the pilot found no item to take/, "pace.none"],
  [/^Git does not know your name and email/, "pace.identity"],
  [/^The project has no first commit/, "pace.no_commit"],
  [/^pilot stopped: a question waits for you/, "pace.question"],
  [/^pilot stopped: an irreversible action/, "pace.irreversible"],
  [/^pilot stopped: "(.+)" keeps failing/, "pace.failing"],
  [/^pilot stopped: /, "pace.sources"],
  [/^paused: \$(\S+) spent, the \$(\S+) day budget is reached/, "pace.day_budget"],
  [/^paused: the default account's window is at (\d+) %, past the (\d+) % quota budget/, "pace.quota_budget"],
  [/^paused outside its hours \((\d+)-(\d+)\)/, "pace.hours"],
  [/^day budget at 80 %: \$(\S+) spent of \$(\S+)/, "pace.day_budget_near"],
  [/^day budget: \$(\S+) spent of \$(\S+)/, "pace.day_budget_spent"],
  [/^paused until the quota resets/, "pace.quota"],
  [/^paused for the off hours: the default account's window is at (\d+) %/, "pace.off_hours"],
  [/^paused: the \$(\S+) off-hours budget is spent/, "pace.off_budget"],
  [/^its items wait: their objective is paused or runs at other hours/, "pace.held"],
];

/**
 * Why the pilot starts nothing more, in French or English, never its inner English; `null` for a reason it does
 * not know, rather than a sentence the person cannot read. `title` names an item from its id.
 */
export function paceReason(
  reason: string | null | undefined,
  title: (id: string) => string = (id) => id,
): string | null {
  if (!reason) return null;
  for (const [re, key] of REASONS) {
    const m = re.exec(reason);
    if (!m) continue;
    return t(key, { a: title(m[1] ?? ""), b: title(m[2] ?? "") });
  }
  return null;
}

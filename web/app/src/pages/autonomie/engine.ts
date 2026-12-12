import { isWorking, itemOfTicket } from "../../doing/rules";
import type { AutonomyStop } from "../../gen/AutonomyStop";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Pilot } from "../../gen/Pilot";
import type { Session } from "../../gen/Session";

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
  if (item.status === "test") return "review";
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
  /** Assistants at work. */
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
  if (stop?.kind === "question" || stop?.kind === "irreversible") return { ...base, state: "waiting" };
  if (stop) return { ...base, state: "blocked" };
  if (open.length === 0) return { ...base, state: "empty" };
  return { ...base, state: working > 0 ? "running" : "ready" };
}

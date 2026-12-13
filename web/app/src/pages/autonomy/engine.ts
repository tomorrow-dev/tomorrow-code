import { isWorking, itemOfTicket } from "../../doing/rules";
import type { AutonomyStop } from "../../gen/AutonomyStop";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Pilot } from "../../gen/Pilot";
import type { PilotPace } from "../../gen/PilotPace";
import type { Session } from "../../gen/Session";
import { type Key, t } from "../../i18n";
import { groupOf, liveStatus } from "../backlog/rows";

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

/** The states of an item whose work has not begun: it waits in the queue, « à venir » on its sheet too. */
const QUEUED = new Set<BacklogItem["status"]>(["proposed", "framing", "ready", "todo"]);

/**
 * The step of an item: the one state its sheet shows (`liveStatus`: its work began once a step ran or an agent works on
 * it, `busy`), and whether its criteria all hold.
 */
export function stageOf(item: BacklogItem, all: readonly BacklogItem[] = [], busy = false): Stage {
  const status = liveStatus(item, all, busy);
  if (status === "done") return "done";
  // As in Work: to validate only once every step is merged and every criterion proved, checked before.
  if (status === "test") return groupOf(item) === "review" ? "review" : "checking";
  if (item.assignee === "you") return "questions";
  if (QUEUED.has(status)) return "todo";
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
      const stage = stageOf(item, items, work.some(isWorking));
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

/**
 * Why the pilot starts nothing more, in French or English, from the code the daemon sends with its values (item
 * titles, a share, a budget); `null` without a code. `say` writes a value for the screen.
 */
export function paceReason(
  pace: Partial<Pick<PilotPace, "code" | "params">> | null | undefined,
  say: (value: string) => string = (value) => value,
): string | null {
  if (!pace?.code) return null;
  const [a = "", b = ""] = (pace.params ?? []).map(say);
  return t(`pace.${pace.code}` satisfies Key, { a, b });
}

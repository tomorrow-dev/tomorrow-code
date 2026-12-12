import { createSignal } from "solid-js";
import type { BacklogItem } from "../../gen/BacklogItem";
import { needsYou } from "./rows";

const HOUR = 3600;
const DAY = 24 * HOUR;

/** The tickets delivered in the last hour and over the last day, the newest first. */
export interface Pace {
  hour: number;
  day: BacklogItem[];
  /** The pilot's heartbeat (spec 5 § 7): tickets in framing, in progress, and waiting for the person. */
  framing: number;
  doing: number;
  you: number;
}

/** Reads the pace of delivery from the items loaded: what went to done in the last hour and day. */
export function paceOf(items: readonly BacklogItem[], now: number): Pace {
  const day = items
    .filter((i) => i.done_at !== null && now - i.done_at < DAY)
    .sort((a, b) => (b.done_at ?? 0) - (a.done_at ?? 0));
  return {
    hour: day.filter((i) => now - (i.done_at ?? 0) < HOUR).length,
    day,
    framing: items.filter((i) => i.status === "framing").length,
    doing: items.filter((i) => i.status === "doing").length,
    you: items.filter(needsYou).length,
  };
}

/** The last pace the Work screen read, so the status of the Autopilot says the same number. */
const [lastPace, setLastPace] = createSignal<Pace | null>(null);

export { lastPace, setLastPace };

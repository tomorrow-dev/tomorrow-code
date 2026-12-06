/** Where a project stands against its cap: none known (0), beyond it, at it, or below it. */
export type SlotState = "uncapped" | "over" | "full" | "free";

export const slotState = (used: number, slots: number): SlotState =>
  slots <= 0 ? "uncapped" : used > slots ? "over" : used >= slots ? "full" : "free";

/** A ceiling a new session falls under: `cap` places of `of`, `used` taken (project, group, host). */
export interface Limit {
  of: string;
  cap: number;
  used: number;
}

/** The first ceiling reached, if any: a limit without a cap never holds a session back. */
export const reached = (limits: Limit[]): Limit | undefined =>
  limits.find((l) => ["full", "over"].includes(slotState(l.used, l.cap)));

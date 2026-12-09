import type { Decision } from "../../gen/Decision";
import type { Question } from "../../gen/Question";

/** What a person picked for one question: an answer (`null` keeps the recommended one) or their own words. */
export type Pick = { choice: string | null; other: boolean; note: string };

export const blank: Pick = { choice: null, other: false, note: "" };

/** The questions a decision asks, each with all its answers, the recommended one first. */
export function questionsOf(d: Decision): Question[] {
  const x = d.detail;
  return x.kind === "scoping" ? x.questions : x.kind === "question" ? [x.question] : [];
}

/** The answer a pick stands for: the recommended one when nothing was picked, the words written for "Other…". */
export function replyOf(p: Pick): { choice: string | null; note: string | null } {
  const note = p.other ? p.note.trim() : "";
  return { choice: note ? null : p.choice, note: note || null };
}

/** Whether the answer `op` (the `j`th of its question) is the one selected. */
export const isSelected = (p: Pick, op: string, j: number): boolean =>
  !p.other && (p.choice === null ? j === 0 : p.choice === op);

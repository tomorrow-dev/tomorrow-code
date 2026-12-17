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

/** The ids of the questions that still wait among `list`. */
export const waitingQuestions = (list: Decision[]): ReadonlySet<string> =>
  new Set(list.flatMap(questionsOf).map((q) => q.id));

/**
 * Whether the reply `r` to `q` would only repeat what settled it: the delay took the recommendation while the person
 * read, and the question no longer waits. Another answer still goes, and the daemon says the question was settled.
 */
export const settledAlready = (
  q: Question,
  r: { choice: string | null; note: string | null },
  waiting: ReadonlySet<string>,
): boolean =>
  q.id !== "" && !waiting.has(q.id) && r.note === null && (r.choice === null || r.choice === q.options[0]);

/** An answer as a person reads it: without the « (Recommended) » mark the model puts on the one it advises. */
export const shownOption = (label: string): string => label.replace(/\s*\(Recommended\)\s*$/, "");

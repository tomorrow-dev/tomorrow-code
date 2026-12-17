import { describe, expect, it } from "vitest";
import type { Decision } from "../../gen/Decision";
import {
  blank,
  isSelected,
  questionsOf,
  replyOf,
  settledAlready,
  shownOption,
  waitingQuestions,
} from "./choices";

const framing = {
  kind: "scoping",
  detail: {
    kind: "scoping",
    questions: [
      { id: "inbox/a", text: "Which store?", options: ["SQLite", "Postgres", "Files"] },
      { id: "inbox/b", text: "When?", options: ["Now", "Later"] },
    ],
  },
} as unknown as Decision;

describe("questions with all their answers", () => {
  it("lists every question of a framing, and the one of a plain question", () => {
    expect(questionsOf(framing).map((q) => q.options.length)).toEqual([3, 2]);
    const plain = {
      kind: "question",
      detail: { kind: "question", question: { id: "", text: "?", options: ["a", "b"] } },
    };
    expect(questionsOf(plain as unknown as Decision)).toHaveLength(1);
    expect(
      questionsOf({ kind: "budget", detail: { kind: "budget", accounts: [] } } as unknown as Decision),
    ).toEqual([]);
  });

  it("selects the recommended answer, the first, until another one is picked", () => {
    const options = ["SQLite", "Postgres", "Files"];
    expect(options.map((op, j) => isSelected(blank, op, j))).toEqual([true, false, false]);
    const second = { choice: "Postgres", other: false, note: "" };
    expect(options.map((op, j) => isSelected(second, op, j))).toEqual([false, true, false]);
    const other = { choice: null, other: true, note: "" };
    expect(options.map((op, j) => isSelected(other, op, j))).toEqual([false, false, false]);
  });

  it("sends the recommended answer by default, the picked one, or the words written", () => {
    expect(replyOf(blank)).toEqual({ choice: null, note: null });
    expect(replyOf({ choice: "Postgres", other: false, note: "" })).toEqual({
      choice: "Postgres",
      note: null,
    });
    expect(replyOf({ choice: null, other: true, note: "  Something else " })).toEqual({
      choice: null,
      note: "Something else",
    });
    expect(replyOf({ choice: null, other: true, note: "  " })).toEqual({ choice: null, note: null });
  });
});

describe("a question the delay settled while it was read", () => {
  const [first, second] = questionsOf(framing);
  if (!first || !second) throw new Error("two questions");
  const waiting = waitingQuestions([
    { ...framing, detail: { kind: "scoping", questions: [second] } } as unknown as Decision,
  ]);

  it("is not sent again with its recommendation", () => {
    expect(settledAlready(first, { choice: null, note: null }, waiting)).toBe(true);
    expect(settledAlready(first, { choice: "SQLite", note: null }, waiting)).toBe(true);
  });

  it("still sends another answer, and a question that waits", () => {
    expect(settledAlready(first, { choice: "Files", note: null }, waiting)).toBe(false);
    expect(settledAlready(first, { choice: null, note: "Redis" }, waiting)).toBe(false);
    expect(settledAlready(second, { choice: null, note: null }, waiting)).toBe(false);
  });
});

describe("an answer as it is read", () => {
  it("drops the model's recommended mark and keeps the rest", () => {
    expect(shownOption("A (Recommended)")).toBe("A");
    expect(shownOption("B")).toBe("B");
  });
});

import { describe, expect, it } from "vitest";
import type { Decision } from "../../gen/Decision";
import { blank, isSelected, questionsOf, replyOf } from "./choices";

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

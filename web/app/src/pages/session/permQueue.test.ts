import { describe, expect, it } from "vitest";
import { front, step } from "./permQueue";

const open = [{ id: "a" }, { id: "b" }, { id: "c" }];

describe("permission queue", () => {
  it("puts the oldest in front until the person moves", () => {
    expect(front(open, null)).toBe(0);
    expect(front(open, "b")).toBe(1);
  });

  it("falls back to the oldest when the chosen one was answered", () => {
    expect(front(open, "gone")).toBe(0);
  });

  it("moves round the queue both ways", () => {
    expect(step(open, 2, 1)).toBe("a");
    expect(step(open, 0, -1)).toBe("c");
    expect(step([], 0, 1)).toBeNull();
  });
});

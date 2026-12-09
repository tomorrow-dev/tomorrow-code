import { describe, expect, it } from "vitest";
import { arrows, criticalPath, type Dated, remaining, spanOf } from "./timeline";

const today = Date.parse("2026-12-09T12:00:00");
const ms = (id: string, extra: Partial<Dated> = {}): Dated => ({
  id,
  project: "/p",
  title: id,
  horizon: "now",
  appetite_days: null,
  due: null,
  done: 0,
  total: 4,
  goal: null,
  start: null,
  after: [],
  health: null,
  health_note: null,
  forecast: null,
  ...extra,
});

describe("spanOf", () => {
  it("ends at due, else start plus appetite, else the end of the horizon column", () => {
    expect(spanOf(ms("a", { due: "2026-12-19" }), today)).toMatchObject({ from: 0, to: 10 });
    expect(spanOf(ms("a", { start: "2026-12-12", appetite_days: 5 }), today)).toMatchObject({
      from: 3,
      to: 8,
    });
    expect(spanOf(ms("a", { horizon: "next" }), today)).toMatchObject({ from: 30, to: 60 });
  });
});

describe("arrows", () => {
  it("is backwards when the successor starts before the predecessor ends", () => {
    const a = spanOf(ms("a", { due: "2026-12-19" }), today);
    const ok = spanOf(ms("b", { start: "2026-12-20", due: "2026-12-30", after: ["a"] }), today);
    const bad = spanOf(ms("c", { start: "2026-12-12", due: "2026-12-30", after: ["a", "zz"] }), today);
    expect(arrows([a, ok, bad])).toEqual([
      { from: "a", to: "b", backwards: false },
      { from: "a", to: "c", backwards: true },
    ]);
  });
});

describe("criticalPath", () => {
  it("follows the longest weighted chain", () => {
    const path = criticalPath([
      { id: "a", after: [], weight: 2 },
      { id: "b", after: ["a"], weight: 3 },
      { id: "c", after: ["a"], weight: 10 },
      { id: "d", after: ["b", "c"], weight: 1 },
      { id: "e", after: [], weight: 5 },
    ]);
    expect(path).toEqual(["a", "c", "d"]);
  });
  it("survives a cycle", () => {
    expect(
      criticalPath([
        { id: "a", after: ["b"], weight: 1 },
        { id: "b", after: ["a"], weight: 1 },
      ]).length,
    ).toBeGreaterThan(0);
  });
});

describe("remaining", () => {
  it("scales the length by what is not done", () => {
    expect(remaining(spanOf(ms("a", { due: "2026-12-19", done: 2 }), today))).toBe(5);
  });
});

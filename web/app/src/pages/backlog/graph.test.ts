import { describe, expect, it } from "vitest";
import type { BacklogItem } from "../../gen/BacklogItem";
import { buildGraph, indented } from "./graph";

const item = (id: string, over: Partial<BacklogItem> = {}): BacklogItem =>
  ({
    id,
    project: "p",
    title: id,
    status: "todo",
    milestone: null,
    rank: id,
    criteria: [],
    links: [],
    assignee: "agent",
    proof: null,
    updated_at: 0,
    done_at: null,
    after: [],
    parent: null,
    priority: "normal",
    estimate: null,
    labels: [],
    iteration: null,
    lane: null,
    fields: {},
    inferred: [],
    steps: [],
    spent_micro_usd: 0,
    batch: [],
    ...over,
  }) as BacklogItem;

describe("buildGraph", () => {
  it("places, holds and flags what can start", () => {
    const g = buildGraph([
      item("a", { status: "done" }),
      item("b", { after: ["a"], estimate: "3" }),
      item("c", { after: ["b"] }),
      item("d", { status: "blocked" }),
      item("e", { after: ["d"] }),
      item("old", { status: "done" }),
    ]);
    const n = (id: string) => g.nodes.find((x) => x.item.id === id);
    expect(n("old")).toBeUndefined();
    expect(n("c")?.depth).toBe(2);
    expect(n("b")?.ready).toBe(true);
    expect(n("c")?.ready).toBe(false);
    expect(n("e")?.held).toBe(true);
    expect(g.nodes.filter((x) => x.critical).map((x) => x.item.id)).toEqual(["b", "c"]);
    expect(g.criticalDays).toBe(4);
    expect(indented(g).map((r) => [r.node.item.id, r.level])).toEqual([
      ["a", 0],
      ["b", 1],
      ["c", 2],
      ["d", 0],
      ["e", 1],
    ]);
  });

  it("survives a cycle", () => {
    const g = buildGraph([item("a", { after: ["b"] }), item("b", { after: ["a"] })]);
    expect(g.nodes).toHaveLength(2);
  });
});

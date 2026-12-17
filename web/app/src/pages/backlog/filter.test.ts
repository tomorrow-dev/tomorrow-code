import { describe, expect, it } from "vitest";
import type { BacklogItem } from "../../gen/BacklogItem";
import { parseFilter, type Row } from "./filter";

const row = (title: string, status: BacklogItem["status"], extra: Partial<Row> = {}): Row => ({
  item: {
    id: title,
    project: "/p",
    title,
    status,
    milestone: null,
    rank: "a",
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
    sheet: {
      goal: null,
      out_of_scope: [],
      assumptions: [],
      verify: null,
      subtasks: [],
      decisions: [],
      review: null,
      review_reason: null,
      budget_tokens: null,
      skills_used: [],
      framed_subtasks: null,
      framed_goal: null,
    },
  },
  milestone: "Bêta",
  ...extra,
});

describe("parseFilter", () => {
  it("keeps everything for an empty filter and matches the title otherwise", () => {
    expect(parseFilter("")(row("Export CSV", "todo"))).toBe(true);
    expect(parseFilter("csv")(row("Export CSV", "todo"))).toBe(true);
    expect(parseFilter("pdf")(row("Export CSV", "todo"))).toBe(false);
  });
  it("ands the words and ors the commas, in French or English", () => {
    const f = parseFilter("état:fini,en-cours jalon:bêta");
    expect(f(row("a", "done"))).toBe(true);
    expect(f(row("a", "blocked"))).toBe(true);
    expect(f(row("a", "todo"))).toBe(false);
    expect(parseFilter("status:todo milestone:zzz")(row("a", "todo"))).toBe(false);
  });
  it("reads who, labels, priority and custom fields", () => {
    expect(parseFilter("who:agent")(row("a", "todo"))).toBe(true);
    expect(parseFilter("qui:moi")(row("a", "todo"))).toBe(false);
    expect(parseFilter("priorité:urgent")(row("a", "todo", { priority: "urgent" }))).toBe(true);
    expect(parseFilter("priority:urgent")(row("a", "todo"))).toBe(false);
    expect(parseFilter("étiquette:front")(row("a", "todo", { labels: ["Front"] }))).toBe(true);
    expect(parseFilter("field.client:acme")(row("a", "todo", { fields: { client: "ACME" } }))).toBe(true);
  });
  it("reads an unknown key as plain text", () => {
    expect(parseFilter("http://x")(row("http://x lien", "todo"))).toBe(true);
  });
});

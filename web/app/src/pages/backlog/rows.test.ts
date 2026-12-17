import { describe, expect, it } from "vitest";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { BacklogStep } from "../../gen/BacklogStep";
import { LANES, laneColumns } from "./backlog";
import { asChip, decidedByYou, dueOf, groupOf, inChip, needsYou } from "./rows";
import { en, fr } from "./strings";
import { wen, wfr } from "./workStrings";

const step = (state: string): BacklogStep => ({
  title: "s",
  state,
  session: null,
  started_at: null,
  ended_at: null,
  cost_micro_usd: 0,
  tokens: 0,
  checking: false,
});

const item = (over: Partial<BacklogItem>): BacklogItem => ({
  id: "a",
  project: "p",
  title: "Pick a delivery day",
  status: "todo",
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
  ...over,
});

const NOW = Date.parse("2026-12-09T12:00:00");
const ms = (due: string | null): BacklogMilestone =>
  ({ id: "m", project: "p", title: "Shop opening", due }) as BacklogMilestone;

describe("the seven groups", () => {
  it("say what the person has to do, not the stored status", () => {
    expect(groupOf(item({ status: "proposed" }))).toBe("ideas");
    expect(groupOf(item({ status: "todo" }))).toBe("next");
    expect(groupOf(item({ status: "doing" }))).toBe("doing");
    expect(groupOf(item({ status: "doing", assignee: "you" }))).toBe("turn");
    expect(groupOf(item({ status: "test" }))).toBe("review");
    expect(groupOf(item({ status: "test", steps: [step("done"), step("running")] }))).toBe("doing");
    expect(groupOf(item({ status: "blocked" }))).toBe("blocked");
    expect(groupOf(item({ status: "done" }))).toBe("done");
  });

  it("count what needs the person", () => {
    expect(needsYou(item({ status: "test" }))).toBe(true);
    expect(needsYou(item({ status: "doing", assignee: "you" }))).toBe(true);
    expect(needsYou(item({ status: "blocked", assignee: "you" }))).toBe(true);
    expect(needsYou(item({ status: "blocked" }))).toBe(false);
    expect(needsYou(item({ status: "doing" }))).toBe(false);
  });
});

describe("the four views", () => {
  it("keep Mine, Blocked and This week", () => {
    expect(inChip("mine", item({ assignee: "you" }), undefined, NOW)).toBe(true);
    expect(inChip("mine", item({ assignee: "you", status: "done" }), undefined, NOW)).toBe(false);
    expect(inChip("blocked", item({ status: "blocked" }), undefined, NOW)).toBe(true);
    expect(inChip("blocked", item({}), undefined, NOW)).toBe(false);
    expect(inChip("week", item({ fields: { due: "2026-12-12" } }), undefined, NOW)).toBe(true);
    expect(inChip("week", item({}), ms("2026-12-30"), NOW)).toBe(false);
    expect(inChip("week", item({}), ms("2026-12-10"), NOW)).toBe(true);
    expect(inChip("all", item({ status: "proposed" }), undefined, NOW)).toBe(true);
  });

  it("read an unknown view as none", () => {
    expect(asChip("mine")).toBe("mine");
    expect(asChip("nope")).toBeNull();
  });

  it("take the date of the item before that of its milestone", () => {
    expect(dueOf(item({ fields: { due: "2026-12-12" } }), ms("2027-01-01"))).toBe("2026-12-12");
    expect(dueOf(item({}), ms("2027-01-01"))).toBe("2027-01-01");
    expect(dueOf(item({}), undefined)).toBeNull();
  });
});

/** The glossary: no internal word reaches a screen, and the lengths hold (docs/internal/design/v2/glossary.md). */
describe("the words of the work screens", () => {
  const BANNED = new RegExp(
    "(?<![\\p{L}])(framing|scoping|pilot|autopilot|Background session|objective|node|slug|backlog|triage|epic|story|ticket|blocked_on|daemon|MCP|hook|sandbox|token|quota|PR|merge|diff|commit|branch|worktree|null|undefined)(?![\\p{L}])",
    "iu",
  );
  /** Capitalised, they are the old buttons; "If you accept" is a sentence of the glossary. */
  const BUTTONS = /(?<![\p{L}])(Accept|Reject|Dismiss|Seen)(?![\p{L}])/u;
  const screens = (dict: Record<string, string>) =>
    Object.entries(dict).filter(([k]) => /^(wl|we|wi|wt|wm|tl)\./.test(k));

  for (const [lang, dict] of [
    ["en", { ...en, ...wen }],
    ["fr", { ...fr, ...wfr }],
  ] as const) {
    it(`show no internal word (${lang})`, () => {
      for (const [key, text] of screens(dict as Record<string, string>))
        expect(text, key).not.toMatch(BANNED);
      for (const [key, text] of screens(dict as Record<string, string>))
        expect(text, key).not.toMatch(BUTTONS);
    });
    it(`keep the lengths of the glossary (${lang})`, () => {
      for (const [key, text] of screens(dict as Record<string, string>)) {
        if (/^(wl\.sub|wi\..*_says|wt\.if_.*_says|we\..*_t)/.test(key))
          expect(text.length, key).toBeLessThanOrEqual(120);
        if (/^(we\..*_a|wt\.(add|later|never)|wi\.(ok|start)|wl\.retry|wm\.add)$/.test(key))
          expect(text.length, key).toBeLessThanOrEqual(24);
      }
    });
  }
});

describe("decidedByYou", () => {
  it("keeps a review and an asked question, not a card blocked by another", () => {
    const review = item({ id: "r", status: "test" });
    const asked = item({ id: "q", status: "proposed" });
    const blocked = item({ id: "b", status: "blocked", after: ["r"] });
    const todo = item({ id: "t", status: "todo", after: ["r"] });
    const got = decidedByYou([review, asked, blocked, todo], new Set(["p#q"]));
    expect(got.map((i) => i.id)).toEqual(["r", "q"]);
  });
  it("keeps a card stopped with a reason for the person", () => {
    const stopped = item({ id: "s", status: "blocked", fields: { blocked: "the merge was reverted" } });
    expect(decidedByYou([stopped], new Set()).map((i) => i.id)).toEqual(["s"]);
  });
  it("leaves out a review whose work is not finished", () => {
    expect(decidedByYou([item({ status: "test", steps: [step("running")] })], new Set())).toEqual([]);
  });
});

describe("board lanes", () => {
  it("keeps what is ready but not started out of « En cours »", () => {
    expect(LANES).toContain("todo");
    expect(laneColumns("doing")).toEqual(["doing", "test"]);
  });
});

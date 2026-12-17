import { describe, expect, it } from "vitest";
import type { BacklogItem } from "../../gen/BacklogItem";
import { duplicates, type KeyAction, keyAction, STATE_OF, typing } from "./keys";

const key = (k: string, extra: Partial<KeyboardEvent> = {}) =>
  keyAction({ key: k, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...extra });

const item = (id: string, title: string, project = "/p/a"): BacklogItem => ({
  id,
  project,
  title,
  status: "proposed",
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
});

describe("the keys of the work", () => {
  const cases: [string, KeyAction][] = [
    ["c", "create"],
    ["j", "next"],
    ["k", "prev"],
    ["ArrowDown", "next"],
    ["ArrowUp", "prev"],
    ["ArrowLeft", "left"],
    ["ArrowRight", "right"],
    ["Enter", "open"],
    ["x", "mark"],
    ["e", "edit"],
    ["/", "filter"],
    ["v", "view"],
    ["1", "todo"],
    ["2", "doing"],
    ["3", "done"],
    ["a", "accept"],
    ["l", "later"],
    ["r", "reject"],
    ["m", "merge"],
    ["Escape", "clear"],
  ];
  it.each(cases)("%s does %s", (k, action) => {
    expect(key(k)).toBe(action);
  });

  it("Shift J and K reorder", () => {
    expect(key("J", { shiftKey: true })).toBe("down");
    expect(key("K", { shiftKey: true })).toBe("up");
  });

  it("the shifted slash still filters (AZERTY), other shifted letters do nothing", () => {
    expect(key("/", { shiftKey: true })).toBe("filter");
    expect(key("C", { shiftKey: true })).toBeNull();
  });

  it("a chord with Ctrl, Cmd or Alt is never a shortcut of the page", () => {
    expect(key("k", { ctrlKey: true })).toBeNull();
    expect(key("k", { metaKey: true })).toBeNull();
    expect(key("c", { altKey: true })).toBeNull();
  });

  it("the number keys give the three states", () => {
    expect(STATE_OF.todo).toBe("todo");
    expect(STATE_OF.doing).toBe("doing");
    expect(STATE_OF.done).toBe("done");
  });

  it("no key acts in a field", () => {
    for (const tagName of ["INPUT", "TEXTAREA", "SELECT"])
      expect(typing({ tagName } as unknown as EventTarget)).toBe(true);
    expect(typing({ tagName: "DIV", isContentEditable: true } as unknown as EventTarget)).toBe(true);
    expect(typing({ tagName: "DIV" } as unknown as EventTarget)).toBe(false);
    expect(typing(null)).toBe(false);
  });
});

describe("duplicates", () => {
  it("finds a title that shares 60 % of its words, in the same project only", () => {
    const a = item("a", "Export CSV file");
    const b = item("b", "Export CSV");
    const c = item("c", "Page de connexion");
    const d = item("d", "Export CSV", "/p/b");
    expect(duplicates(a, [a, b, c, d]).map((i) => i.id)).toEqual(["b"]);
  });

  it("ignores accents and case", () => {
    expect(duplicates(item("a", "Fenêtre d'accueil"), [item("b", "fenetre accueil")])).toHaveLength(1);
  });
});

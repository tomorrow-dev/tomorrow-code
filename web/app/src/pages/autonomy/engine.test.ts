import { describe, expect, it } from "vitest";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Session } from "../../gen/Session";
import { t } from "../../i18n";
import { engineOf, paceReason, rowsOf, stageOf } from "./engine";

const item = (over: Partial<BacklogItem> = {}): BacklogItem =>
  ({
    id: "a",
    project: "/p",
    title: "A",
    status: "todo",
    criteria: [],
    steps: [],
    spent_micro_usd: 0,
    assignee: "agent",
    updated_at: 0,
    done_at: null,
    ...over,
  }) as BacklogItem;

const work = (over: Partial<Session> = {}): Session =>
  ({
    id: "s1",
    project: "/p",
    ticket: "tracked:/p#item:a",
    state: "working",
    started_at: 1,
    ...over,
  }) as Session;

describe("stageOf", () => {
  it("follows the backlog and the proofs of the criteria", () => {
    expect(stageOf(item())).toBe("todo");
    expect(stageOf(item({ status: "doing" }))).toBe("building");
    expect(stageOf(item({ status: "doing", assignee: "you" }))).toBe("questions");
    const proven = [{ text: "x", proof: "y" }];
    expect(stageOf(item({ status: "doing", criteria: proven }))).toBe("checking");
    expect(stageOf(item({ status: "test" }))).toBe("review");
    const unproved = [{ text: "x", proof: null }];
    expect(stageOf(item({ status: "test", criteria: unproved }))).toBe("checking");
    expect(stageOf(item({ status: "done" }))).toBe("done");
  });
  it("keeps an item not begun in the queue, as its sheet says « à venir »", () => {
    expect(stageOf(item({ status: "ready" }))).toBe("todo");
    expect(stageOf(item({ status: "framing" }))).toBe("todo");
    expect(stageOf(item({ status: "ready" }), [], true)).toBe("building");
  });
});

describe("rowsOf", () => {
  it("leaves ideas out and lists the work of each item, linked work included", () => {
    const rows = rowsOf(
      [item({ status: "proposed", id: "idea" }), item({ status: "doing" })],
      [work(), work({ id: "s2", state: "done", started_at: 2 })],
    );
    expect(rows).toHaveLength(1);
    expect(rows[0]?.status).toBe("run");
    expect(rows[0]?.work.map((s) => s.id)).toEqual(["s2", "s1"]);
  });
});

describe("engineOf", () => {
  const rows = rowsOf([item(), item({ id: "b", title: "B", status: "doing" })], []);
  it("says the pause of the person first, then the stop, then what runs", () => {
    expect(engineOf(rows, "off", { kind: "quota", detail: null }, false, 0).state).toBe("paused");
    expect(engineOf(rows, "always", { kind: "quota", detail: null }, false, 0).state).toBe("quota");
    expect(engineOf(rows, "always", { kind: "question", detail: null }, false, 0).state).toBe("waiting");
    expect(engineOf(rows, "always", { kind: "question", detail: null }, false, 2).state).toBe("running");
    expect(engineOf(rows, "always", { kind: "failures", detail: "B" }, false, 0).state).toBe("blocked");
    expect(engineOf(rows, "always", null, false, 2).state).toBe("running");
    expect(engineOf(rows, "always", null, false, 0).state).toBe("ready");
    expect(engineOf(rows, "always", null, true, 0).state).toBe("offline");
    expect(engineOf([], "always", null, false, 0).state).toBe("empty");
  });
  it("names the next item of the queue", () => {
    expect(engineOf(rows, "always", null, false, 1)).toMatchObject({ next: "A", queued: 1, working: 1 });
  });
});

describe("paceReason", () => {
  it("says the pilot's reason from its code and values, and nothing without a code", () => {
    expect(paceReason({ code: "wip", params: [] })).toBe(t("pace.wip"));
    expect(
      paceReason({ code: "waits_on", params: ["**Login**", "Accounts"] }, (v) => v.replaceAll("*", "")),
    ).toBe(t("pace.waits_on", { a: "Login", b: "Accounts" }));
    expect(paceReason({ code: "off_hours", params: ["59"] })).toBe(t("pace.off_hours", { a: "59" }));
    expect(paceReason({ code: "question" })).toBe(t("pace.question"));
    expect(paceReason({})).toBeNull();
    expect(paceReason(null)).toBeNull();
  });
});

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
  it("says the pilot's reasons in the person's words, and nothing it does not know", () => {
    expect(paceReason("the limit of items in progress is reached: it waits for one to finish")).toBe(
      t("pace.wip"),
    );
    expect(paceReason("no open item: ab12 waits for cd34, not delivered", (id) => id.toUpperCase())).toBe(
      t("pace.waits_on", { a: "AB12", b: "CD34" }),
    );
    expect(paceReason("no open item: each one is delivered, proposed or waits for its predecessors")).toBe(
      t("pace.nothing"),
    );
    expect(paceReason("pilot stopped: a question waits for you")).toBe(t("pace.question"));
    expect(paceReason("something new the pilot says")).toBeNull();
    expect(paceReason(null)).toBeNull();
  });
});

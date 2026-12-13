import { describe, expect, it } from "vitest";
import type { Doing } from "../gen/Doing";
import { itemOfTicket, live, phaseOf, phaseOfDoing, sessionTitle } from "./rules";

const doing = (kind: Doing["kind"], target = ""): Doing => ({ kind, target, at: 0 });

describe("phaseOfDoing", () => {
  it("reads for reads and searches, writes for edits", () => {
    expect(phaseOfDoing(doing("read", "src/a.rs"))).toBe("reading");
    expect(phaseOfDoing(doing("grep", "fn main"))).toBe("reading");
    expect(phaseOfDoing(doing("edit", "src/a.rs"))).toBe("writing");
    expect(phaseOfDoing(doing("reasoning"))).toBe("thinking");
  });
  it("tells a test, a build and a save from other commands", () => {
    expect(phaseOfDoing(doing("bash", "cargo test -p tmrw"))).toBe("testing");
    expect(phaseOfDoing(doing("bash", "pnpm -C web/app vitest run"))).toBe("testing");
    expect(phaseOfDoing(doing("bash", "cargo check -j 2"))).toBe("building");
    expect(phaseOfDoing(doing("bash", "git commit -m x"))).toBe("saving");
    expect(phaseOfDoing(doing("bash", "ls -la"))).toBe("working");
  });
  it("a subagent is delegated work", () => {
    expect(phaseOfDoing(doing("other", "Explore: find the router"))).toBe("delegating");
    expect(phaseOfDoing(doing("other", "WebFetch"))).toBe("working");
  });
});

describe("phaseOf", () => {
  const s = (state: "working" | "waiting" | "done", d?: Doing) => ({ state, started_at: 100, doing: d });
  it("a session with nothing done yet is starting, then thinking", () => {
    expect(phaseOf(s("working"), 105)).toBe("starting");
    expect(phaseOf(s("working"), 200)).toBe("thinking");
  });
  it("the state wins over the last call", () => {
    expect(phaseOf(s("waiting", doing("edit")), 105)).toBe("waiting");
    expect(phaseOf(s("done", doing("edit")), 105)).toBe("done");
    expect(phaseOf(s("working", doing("edit")), 105)).toBe("writing");
  });
});

describe("itemOfTicket, live", () => {
  it("takes the item of a tracked ticket", () => {
    expect(itemOfTicket("tracked:/a/b#item:k7m2")).toBe("k7m2");
    expect(itemOfTicket(null)).toBeNull();
    expect(itemOfTicket("backlog:/a#fp:1")).toBeNull();
  });
  it("counts in seconds first", () => {
    expect(live(40)).toBe("40 s");
    expect(live(125)).toBe("2 min");
    expect(live(3900)).toBe("1 h 05");
    expect(live(7200)).toBe("2 h");
  });
});

describe("sessionTitle", () => {
  const items = [{ id: "k7m2", project: "/p", title: "Fix the login" }];
  const s = (title: string, ticket: string | null) => ({ title, ticket, project: "/p" });
  it("keeps a real title", () => {
    expect(sessionTitle(s("Bench", null), items, "Untitled")).toBe("Bench");
  });
  it("takes the title of the item for an empty title or a raw id", () => {
    expect(sessionTitle(s("", "tracked:/p#item:k7m2"), items, "Untitled")).toBe("Fix the login");
    expect(sessionTitle(s("c249432f", "tracked:/p#item:k7m2"), items, "Untitled")).toBe("Fix the login");
  });
  it("never shows an id or nothing", () => {
    expect(sessionTitle(s("c249432f", null), items, "Untitled")).toBe("Untitled");
    expect(sessionTitle(s("  ", "tracked:/p#item:zzzz"), items, "Untitled")).toBe("Untitled");
  });
  it("replaces an excuse or the pilot's inner name with the item's title", () => {
    const excuse = "I'm ready to help, but I don't see a user's first message yet";
    expect(sessionTitle(s(excuse, null), items, "Untitled")).toBe("Untitled");
    expect(sessionTitle(s("supervision of node 1959", "tracked:/p#item:k7m2"), items, "Untitled")).toBe(
      "Fix the login",
    );
  });
});

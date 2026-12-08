import { describe, expect, it } from "vitest";
import { cacheHit, FOOTMODE, hooksByEvent, memoryNote, missLine, rulesOf, skillRows } from "./context";
import { parseSlash } from "./slash";
import { fr } from "./strings";

describe("permission modes", () => {
  it("each mode has its own footer line, acceptEdits is not the auto mode", () => {
    const line = (k: string) => (fr as Record<string, string>)[k];
    for (const key of Object.values(FOOTMODE)) expect(line(key), key).toBeTruthy();
    expect(line(FOOTMODE.accept_edits)).toBe("⏵⏵ éditions acceptées");
    expect(line(FOOTMODE.bypass)).not.toBe(line(FOOTMODE.auto));
  });
});

describe("/context cache", () => {
  const cache = {
    turns: 4,
    read_k: 30,
    written_k: 8,
    input_k: 2,
    misses: [
      { cause: "ttl_expired", count: 1 },
      { cause: "first_turn", count: 2 },
    ],
  };

  it("gives the hit rate, none before a call", () => {
    expect(cacheHit(cache)).toBe(75);
    expect(cacheHit({ ...cache, read_k: 0, written_k: 0, input_k: 0 })).toBeNull();
  });

  it("names the misses, most frequent first", () => {
    expect(missLine(cache)).toBe("first_turn ×2 · ttl_expired");
  });
});

describe("/skills", () => {
  it("lists the skills only, the most costly first", () => {
    const rows = skillRows([
      { name: "help", summary: "", kind: "built_in" },
      { name: "a", summary: "", kind: "skill", shown: "on", tokens: 5, source: "user" },
      { name: "b", summary: "", kind: "plugin", shown: "off", tokens: 40, source: "plugin" },
    ]);
    expect(rows.map((r) => r.name)).toEqual(["b", "a"]);
  });
});

describe("/sandbox and /permissions", () => {
  const say = { cost: "", help: "", usage: "usage" };
  it("open their sheet bare, and go to the host as text with arguments", () => {
    expect(parseSlash("/sandbox", say)).toEqual({ sheet: "sandbox" });
    expect(parseSlash("/permissions ", say)).toEqual({ sheet: "permissions" });
    expect(parseSlash("/permissions allow Read", say)).toBeNull();
    expect(parseSlash("/sandbox mode off", say)).toBeNull();
  });

  it("groups the rules by behavior, in the order of the files", () => {
    const rules = [
      { behavior: "deny", rule: "Bash(rm:*)", origin: "a" },
      { behavior: "allow", rule: "Read", origin: "b" },
      { behavior: "deny", rule: "WebFetch", origin: "c" },
    ] as const;
    expect(rulesOf([...rules], "deny").map((r) => r.rule)).toEqual(["Bash(rm:*)", "WebFetch"]);
    expect(rulesOf([...rules], "ask")).toEqual([]);
  });
});

describe("/hooks", () => {
  it("groups the hooks by event, in the order of the files", () => {
    const hook = (event: string, handler: string) => ({
      event,
      matcher: "*",
      handler,
      source: "user",
      file: "f",
    });
    const rows = hooksByEvent([hook("Stop", "a"), hook("PreToolUse", "b"), hook("Stop", "c")]);
    expect(rows.map(([e, hs]) => [e, hs.map((h) => h.handler)])).toEqual([
      ["Stop", ["a", "c"]],
      ["PreToolUse", ["b"]],
    ]);
  });

  it("opens its sheet bare", () => {
    expect(parseSlash("/hooks", { cost: "", help: "", usage: "" })).toEqual({ sheet: "hooks" });
  });
});

describe("/memory", () => {
  it("tells the scope of each file, and its lines or that it is missing", () => {
    expect(memoryNote({ scope: "Project", path: "/p/CLAUDE.md", text: "a\nb" })).toBe("Project · 2 l.");
    expect(memoryNote({ scope: "User", path: "/h/CLAUDE.md", text: null })).toBe("User · —");
  });

  it("opens its sheet bare, and goes to the host as text with arguments", () => {
    const say = { cost: "", help: "", usage: "" };
    expect(parseSlash("/memory", say)).toEqual({ sheet: "memory" });
    expect(parseSlash("/memory now", say)).toBeNull();
  });
});

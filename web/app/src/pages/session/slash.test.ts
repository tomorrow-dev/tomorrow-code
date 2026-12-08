import { describe, expect, it } from "vitest";
import { accountRows, mcpAction, mcpRows, shellCommand, shellOutput, statusKey } from "./context";
import { parseSlash } from "./slash";

const say = { cost: "cost", help: "help", usage: "usage" };

describe("/branch and /mcp", () => {
  it("/branch takes an optional name, /fork too", () => {
    expect(parseSlash("/branch", say)).toEqual({ branch: "" });
    expect(parseSlash("/fork try b", say)).toEqual({ branch: "try b" });
    expect(parseSlash("/branch --turns 2 early", say)).toEqual({ branch: "early", turns: 2 });
  });

  it("/mcp opens the servers sheet", () => {
    expect(parseSlash("/mcp", say)).toEqual({ sheet: "mcp" });
  });

  it("lists the fallen servers first, and restarts all but the connected ones", () => {
    const rows = mcpRows([
      { name: "b", status: "connected" },
      { name: "c", status: "failed", error: "gone" },
      { name: "a", status: "disabled" },
    ]);
    expect(rows.map((s) => s.name)).toEqual(["c", "a", "b"]);
    expect(rows.map(mcpAction)).toEqual(["connect", "connect", "disconnect"]);
  });
});

describe("/login and /logout", () => {
  it("both open the accounts sheet", () => {
    expect(parseSlash("/login", say)).toEqual({ sheet: "accounts" });
    expect(parseSlash("/logout", say)).toEqual({ sheet: "accounts" });
  });

  it("lists the accounts by provider, then name", () => {
    const a = (provider: string, name: string) => ({ provider, name, method: "oauth", source: "tmrw" });
    const rows = accountRows([a("openai", "b"), a("anthropic", "z"), a("anthropic", "a")]);
    expect(rows.map((r) => `${r.provider}/${r.name}`)).toEqual(["anthropic/a", "anthropic/z", "openai/b"]);
  });
});

describe("! and statusLine", () => {
  it("takes the command after a leading !", () => {
    expect(shellCommand("!ls -la")).toBe("ls -la");
    expect(shellCommand("  ! git status ")).toBe("git status");
    expect(shellCommand("!")).toBeNull();
    expect(shellCommand("ls")).toBeNull();
  });

  it("shows the output then the errors, cut to its last lines", () => {
    expect(shellOutput({ stdout: "a\n", stderr: "b\n" })).toBe("a\nb");
    expect(shellOutput({ stdout: "1\n2\n3\n", stderr: "" }, 2)).toBe("…\n2\n3");
  });

  it("asks the status line again when a turn ends or the model changes", () => {
    const h = { id: "s", state: "idle", model: "opus", permission: "default", cost: "$0.10" };
    expect(statusKey(h, 1)).toBe(statusKey({ ...h }, 1));
    expect(statusKey(h, 2)).not.toBe(statusKey(h, 1));
    expect(statusKey({ ...h, model: "haiku" }, 1)).not.toBe(statusKey(h, 1));
  });
});

describe("exit", () => {
  it("exit or quit alone leaves as /exit does", () => {
    expect(parseSlash("/exit", say)).toEqual({ exit: true });
    expect(parseSlash(" exit ", say)).toEqual({ exit: true });
    expect(parseSlash("quit", say)).toEqual({ exit: true });
    expect(parseSlash("exit now", say)).toBeNull();
  });
});

describe("commands of the core and of the page", () => {
  it("/btw, /subtask and /goal carry their text, /goal clear clears", () => {
    expect(parseSlash("/btw why?", say)).toEqual({ command: { type: "aside", question: "why?" } });
    expect(parseSlash("/subtask lint", say)).toEqual({ command: { type: "subtask", task: "lint" } });
    expect(parseSlash("/goal tests pass", say)).toEqual({
      command: { type: "set_goal", condition: "tests pass" },
    });
    expect(parseSlash("/goal clear", say)).toEqual({ command: { type: "clear_goal" } });
    expect(parseSlash("/btw", say)).toEqual({ say: "usage" });
  });

  it("/copy takes how many answers back, /t a ticket", () => {
    expect(parseSlash("/copy", say)).toEqual({ copy: 1 });
    expect(parseSlash("/copy 2", say)).toEqual({ copy: 2 });
    expect(parseSlash("/copy x", say)).toEqual({ say: "usage" });
    expect(parseSlash("/t fix the foot", say)).toEqual({ ticket: "fix the foot" });
  });
});

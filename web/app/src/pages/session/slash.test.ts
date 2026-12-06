import { describe, expect, it } from "vitest";
import { mcpAction, mcpRows } from "./context";
import { parseSlash } from "./slash";

const say = { cost: "cost", help: "help", usage: "usage" };

describe("/branch and /mcp", () => {
  it("/branch takes an optional name, /fork too", () => {
    expect(parseSlash("/branch", say)).toEqual({ branch: "" });
    expect(parseSlash("/fork try b", say)).toEqual({ branch: "try b" });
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

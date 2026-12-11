import { describe, expect, it } from "vitest";
import { modelPick, modelRows, PRESETS } from "./models";

describe("presets", () => {
  it("send the model id, never the label, and the effort apart", () => {
    const medium = PRESETS.find((p) => p.label === "opus-5.5" && p.effort === "medium");
    expect(medium && modelPick("s1", "", medium.model, medium.effort)).toEqual([
      { cmd: "set_model", id: "s1", model: "claude-opus-5-5" },
      { cmd: "session", session: "s1", command: { type: "effort", effort: "medium" } },
    ]);
    for (const p of PRESETS) expect(p.model).not.toMatch(/[ ·]/);
  });
});

describe("/model", () => {
  const listed = [{ name: "claude-opus-5-5", efforts: ["low", "high"] }];

  it("lists the host's models, the session's own first when the host lacks it", () => {
    expect(modelRows(listed, "claude-opus-5-5")).toEqual([{ name: "auto", efforts: [] }, ...listed]);
    expect(modelRows(listed, "local/mine").map((m) => m.name)).toEqual([
      "auto",
      "local/mine",
      "claude-opus-5-5",
    ]);
  });

  it("relaunches on another model, then sends the effort to the session", () => {
    expect(modelPick("s1", "claude-opus-5-5", "claude-opus-5-5", "high")).toEqual([
      { cmd: "session", session: "s1", command: { type: "effort", effort: "high" } },
    ]);
    expect(modelPick("s1", "a", "b", "auto")).toEqual([
      { cmd: "set_model", id: "s1", model: "b" },
      { cmd: "session", session: "s1", command: { type: "auto_effort" } },
    ]);
    expect(modelPick("s1", "a", "a", null)).toEqual([]);
  });
});

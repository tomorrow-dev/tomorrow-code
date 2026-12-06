import { describe, expect, it } from "vitest";
import { MODELS, modelPick, modelRows, modelsFor } from "./models";

describe("modelsFor", () => {
  it("offers the session's own model first when the list lacks it", () => {
    expect(modelsFor("demo/model")[0]).toBe("demo/model");
    expect(modelsFor("opus-5.5 · medium")).toEqual(MODELS);
  });
});

describe("/model", () => {
  const listed = [{ name: "claude-opus-5-5", efforts: ["low", "high"] }];

  it("lists the host's models, the session's own first when the host lacks it", () => {
    expect(modelRows(listed, "claude-opus-5-5")).toEqual(listed);
    expect(modelRows(listed, "local/mine").map((m) => m.name)).toEqual(["local/mine", "claude-opus-5-5"]);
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

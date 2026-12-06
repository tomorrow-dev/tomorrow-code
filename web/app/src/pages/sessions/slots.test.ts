import { describe, expect, it } from "vitest";
import { reached, slotState } from "./slots";

describe("slotState", () => {
  it("never calls a project without a cap full", () => {
    expect(slotState(0, 0)).toBe("uncapped");
    expect(slotState(2, 0)).toBe("uncapped");
    expect(slotState(2, 2)).toBe("full");
    expect(slotState(3, 2)).toBe("over");
    expect(slotState(1, 2)).toBe("free");
  });
});

describe("reached", () => {
  it("holds a session back only at a real ceiling of the project, group or host", () => {
    expect(reached([{ of: "/p/demo-api", cap: 0, used: 0 }])).toBeUndefined();
    expect(
      reached([
        { of: "/p/demo-api", cap: 0, used: 1 },
        { of: "group", cap: 0, used: 1 },
        { of: "local", cap: 8, used: 0 },
      ]),
    ).toBeUndefined();
    expect(reached([{ of: "group", cap: 2, used: 2 }])?.of).toBe("group");
    expect(reached([{ of: "local", cap: 8, used: 8 }])?.of).toBe("local");
  });
});

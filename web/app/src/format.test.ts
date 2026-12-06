import { describe, expect, it } from "vitest";
import { age, isProject, remaining } from "./format";

describe("format", () => {
  it("speaks of days in English by default", () => {
    expect(age(0, 3 * 86400)).toBe("3 d");
    expect(remaining(3 * 86400 + 5 * 3600, 0)).toBe("3 d 5 h");
  });

  it("finds a project by its id or its short name", () => {
    expect(isProject("/home/me/demo-site", "demo-site")).toBe(true);
    expect(isProject("/home/me/demo-site", "/home/me/demo-site")).toBe(true);
    expect(isProject("/home/me/demo-api", "demo-site")).toBe(false);
    expect(isProject("/home/me/demo-api", "")).toBe(false);
  });
});

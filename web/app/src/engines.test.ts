import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const read = (name: string) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");

describe("Node requirement", () => {
  it("declares Node >=22.18 in engines", () => {
    expect(JSON.parse(read("package.json")).engines.node).toBe(">=22.18");
  });
  it("makes pnpm enforce it", () => {
    expect(read(".npmrc")).toMatch(/^engine-strict=true$/m);
    expect(read("pnpm-workspace.yaml")).toMatch(/^engineStrict: true$/m);
  });
});

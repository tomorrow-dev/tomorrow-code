import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

test("rewind sends the prompt count to the daemon, never a time", () => {
  for (const file of ["Feed.tsx", "Inspect.tsx"]) {
    const source = readFileSync(new URL(`./${file}`, import.meta.url), "utf8");
    expect(source).toContain('cmd: "rewind_session"');
    expect(source).not.toContain("code_since");
  }
});

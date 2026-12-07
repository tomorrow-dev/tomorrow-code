import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

const SRC = new URL(".", import.meta.url).pathname;
// `net.ts` is the network module; the service worker has no page to show an error in.
const ALLOWED = new Set(["net.ts", "sw/push.ts"]);

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "gen" ? [] : files(path);
    return /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name) ? [path] : [];
  });
}

describe("network", () => {
  it("goes through net.ts: no direct fetch elsewhere", () => {
    const direct = files(SRC)
      .map((path) => relative(SRC, path))
      .filter((path) => !ALLOWED.has(path))
      .filter((path) => /(^|[^\w.])fetch\(/m.test(readFileSync(join(SRC, path), "utf8")));
    expect(direct).toEqual([]);
  });
});

import { describe, expect, it } from "vitest";
import { cacheHit, missLine } from "./context";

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

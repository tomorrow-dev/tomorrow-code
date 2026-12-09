import { describe, expect, it } from "vitest";
import { createStreamWatch } from "./streamWatch";

function clock() {
  let t = 0;
  return { now: () => t, at: (ms: number) => void (t = ms) };
}

describe("createStreamWatch", () => {
  it("does not mind pieces that come steadily", () => {
    const c = clock();
    const w = createStreamWatch(c.now);
    for (let i = 0; i < 200; i++) {
      c.at(i * 50);
      expect(w.text()).toBe(false);
    }
    expect(w.stats().bursts).toBe(0);
  });

  it("says buffered after two silences each ended by pieces that come together", () => {
    const c = clock();
    const w = createStreamWatch(c.now);
    const burst = (from: number) => {
      const done: boolean[] = [];
      for (const at of [from, from + 1, from + 2]) {
        c.at(at);
        done.push(w.text());
      }
      return done;
    };
    c.at(0);
    w.text();
    expect(burst(2000)).toEqual([false, false, false]);
    expect(burst(5000)).toEqual([false, false, true]);
  });

  it("ignores what a new connection replays at once", () => {
    const c = clock();
    const w = createStreamWatch(c.now);
    c.at(0);
    w.text();
    w.reset();
    for (const at of [3000, 3001, 3002, 3003]) {
      c.at(at);
      expect(w.text()).toBe(false);
    }
    expect(w.stats().bursts).toBe(0);
  });
});

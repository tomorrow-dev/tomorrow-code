import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, acts, markOf, resetActivity, runningCount, saved, undo } from "./store";

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  resetActivity();
  vi.useRealTimers();
});

const toggle = (box: { value: string }) => () => {
  box.value = "b";
  return () => {
    box.value = "a";
  };
};

describe("act", () => {
  it("applies at once, then validates", async () => {
    const box = { value: "a" };
    const done = act({ label: "set", target: "x", apply: toggle(box), run: async () => undefined });
    expect(box.value).toBe("b");
    expect(acts()[0]?.state).toBe("running");
    expect(runningCount()).toBe(1);
    expect(markOf("x")).toBe("running");
    expect(await done).toBe(true);
    expect(acts()[0]?.state).toBe("done");
    expect(markOf("x")).toBe("done");
    await vi.advanceTimersByTimeAsync(3000);
    expect(markOf("x")).toBeUndefined();
    expect(saved()).toHaveLength(1);
  });

  it("puts the old value back on a refusal and keeps the reason", async () => {
    const box = { value: "a" };
    const ok = await act({ label: "set", apply: toggle(box), run: async () => "Budget dépassé" });
    expect(ok).toBe(false);
    expect(box.value).toBe("a");
    expect(acts()[0]).toMatchObject({ state: "refused", reason: "Budget dépassé" });
  });

  it("reads a throw and `false` as a refusal", async () => {
    const boom = async () => {
      throw new Error("boom");
    };
    expect(await act({ label: "a", run: boom })).toBe(false);
    expect(acts()[0]?.reason).toBe("boom");
    expect(await act({ label: "b", run: () => false })).toBe(false);
    expect(acts()[0]?.state).toBe("refused");
  });

  it("offers undo after a taken action, then lets it go", async () => {
    const inverse = vi.fn();
    const box = { value: "a" };
    await act({ label: "set", apply: toggle(box), run: async () => undefined, undo: inverse });
    expect(acts()[0]?.undoable).toBe(true);
    undo(acts()[0]?.id ?? 0);
    await vi.advanceTimersByTimeAsync(0);
    expect(box.value).toBe("a");
    expect(inverse).toHaveBeenCalledOnce();
    expect(acts()[0]?.state).toBe("undone");

    await act({ label: "again", run: async () => undefined, undo: inverse });
    await vi.advanceTimersByTimeAsync(7000);
    expect(acts()[0]?.undoable).toBe(false);
    expect(inverse).toHaveBeenCalledOnce();
  });

  it("sends a held action after its delay", async () => {
    const run = vi.fn(async () => undefined);
    const p = act({ label: "held", holdMs: 5000, run });
    expect(acts()[0]?.undoable).toBe(true);
    await vi.advanceTimersByTimeAsync(4000);
    expect(run).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1500);
    expect(run).toHaveBeenCalledOnce();
    expect(await p).toBe(true);
  });

  it("reads a held action as done at once and keeps it done once sent", async () => {
    const run = vi.fn(async () => undefined);
    void act({ label: "held", holdMs: 5000, run });
    expect(acts()[0]?.state).toBe("done");
    expect(acts()[0]?.undoable).toBe(true);
    expect(runningCount()).toBe(0);
    await vi.advanceTimersByTimeAsync(5500);
    expect(run).toHaveBeenCalledOnce();
    expect(acts()[0]?.state).toBe("done");
    expect(runningCount()).toBe(0);
    const no = act({ label: "no", holdMs: 100, run: async () => "non" });
    await vi.advanceTimersByTimeAsync(200);
    expect(await no).toBe(false);
    expect(acts()[0]?.state).toBe("refused");
  });

  it("never sends a held action that is undone", async () => {
    const run = vi.fn(async () => undefined);
    const box = { value: "a" };
    const p = act({ label: "held", holdMs: 5000, apply: toggle(box), run });
    expect(box.value).toBe("b");
    undo(acts()[0]?.id ?? 0);
    expect(await p).toBe(false);
    await vi.advanceTimersByTimeAsync(6000);
    expect(run).not.toHaveBeenCalled();
    expect(box.value).toBe("a");
    expect(acts()[0]?.state).toBe("undone");
  });

  it("sends the actions of one key in order", async () => {
    const order: string[] = [];
    const slow = (name: string, ms: number) => async () => {
      await new Promise((r) => setTimeout(r, ms));
      order.push(name);
      return undefined;
    };
    const a = act({ label: "1", key: "k", run: slow("1", 100) });
    const b = act({ label: "2", key: "k", run: slow("2", 10) });
    await vi.advanceTimersByTimeAsync(300);
    await Promise.all([a, b]);
    expect(order).toEqual(["1", "2"]);
  });

  it("keeps the latest lines only, newest first", async () => {
    for (let i = 0; i < 12; i++) await act({ label: `n${i}`, run: async () => undefined });
    expect(acts()).toHaveLength(8);
    expect(acts()[0]?.label).toBe("n11");
  });
});

import { afterEach, describe, expect, it, vi } from "vitest";
import { daemonStarting, http } from "./net";

const starting = () =>
  new Response('{"status":"starting"}', { status: 503, headers: { "retry-after": "1" } });

describe("a daemon that is starting", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("is asked again until it answers, with no error", async () => {
    vi.useFakeTimers();
    const answers = [starting(), starting(), new Response("{}", { status: 200 })];
    const fetcher = vi.fn(async () => answers.shift() as Response);
    vi.stubGlobal("fetch", fetcher);
    const pending = http("/api/system");
    await vi.advanceTimersByTimeAsync(0);
    expect(daemonStarting()).toBe(true);
    await vi.advanceTimersByTimeAsync(2000);
    const res = await pending;
    expect(res.status).toBe(200);
    expect(fetcher).toHaveBeenCalledTimes(3);
    expect(daemonStarting()).toBe(false);
  });

  it("leaves a 503 without Retry-After to the usual error", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response("down", { status: 503 })),
    );
    const res = await http("/api/system", undefined, { background: true });
    expect(res.status).toBe(503);
    expect(daemonStarting()).toBe(false);
  });
});

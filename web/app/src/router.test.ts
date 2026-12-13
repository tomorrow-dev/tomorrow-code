import { describe, expect, it, vi } from "vitest";

describe("navigate", () => {
  it("scrolls to the top for a new page only, never for a parameter rewritten in place", async () => {
    let href = "http://tmrw.test/session?s=abc";
    const scrollTo = vi.fn();
    const set = (_: unknown, __: string, to: URL) => {
      href = String(to);
    };
    vi.stubGlobal("location", {
      get href() {
        return href;
      },
      get pathname() {
        return new URL(href).pathname;
      },
      get search() {
        return new URL(href).search;
      },
      origin: "http://tmrw.test",
    });
    vi.stubGlobal("history", { state: null, replaceState: set, pushState: set });
    vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {} });
    vi.stubGlobal("window", { addEventListener: () => {}, scrollTo });
    const { navigate, setProject } = await import("./router");

    setProject("p1");
    expect(scrollTo).not.toHaveBeenCalled();
    navigate("/session?s=def");
    expect(scrollTo).toHaveBeenCalledWith(0, 0);
    vi.unstubAllGlobals();
  });
});

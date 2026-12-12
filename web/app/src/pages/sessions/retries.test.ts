import { describe, expect, it } from "vitest";
import { retries } from "./retries";

const run = (id: string, state: string, started_at: number, title = "Ajouter les tests") => ({
  id,
  project: "/p",
  ticket: "t1",
  title,
  state,
  started_at,
});

describe("retries", () => {
  it("folds a dead session into the retry that took over its step", () => {
    const r = retries([run("a", "failed", 1), run("b", "done", 2), run("c", "failed", 1, "Autre")]);
    expect([...r.hidden]).toEqual(["a"]);
    expect(r.count.get("b")).toBe(1);
  });
  it("keeps the last attempt even when it failed", () => {
    const r = retries([run("a", "failed", 1), run("b", "failed", 2)]);
    expect([...r.hidden]).toEqual(["a"]);
    expect(r.count.get("b")).toBe(1);
  });
});

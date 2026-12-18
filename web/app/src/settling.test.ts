import { describe, expect, it } from "vitest";
import { hiddenDecision, hiddenItem, reconciled, settleHere, unsettle } from "./settling";

describe("settling", () => {
  const m = new Map([["d1", { item: "p#a", left: null as number | null }]]);
  it("keeps a decision the daemon still lists", () => {
    expect(reconciled(m, new Set(["d1"]), 4, 9).has("d1")).toBe(true);
  });
  it("drops it only once the items were read after it left", () => {
    const gone = reconciled(m, new Set(), 4, 4);
    expect(gone.get("d1")?.left).toBe(4);
    expect(reconciled(gone, new Set(), 4, 4).has("d1")).toBe(true);
    expect(reconciled(gone, new Set(), 5, 5).has("d1")).toBe(false);
  });
  it("never drops it before it disappeared", () => {
    expect(reconciled(m, new Set(["d1"]), 4, 99).has("d1")).toBe(true);
  });
  it("hides and shows back", () => {
    settleHere([{ id: "d2", item: "p#b" }]);
    expect(hiddenDecision("d2")).toBe(true);
    expect(hiddenItem("p#b")).toBe(true);
    unsettle(["d2"]);
    expect(hiddenDecision("d2")).toBe(false);
    expect(hiddenItem("p#b")).toBe(false);
  });
});

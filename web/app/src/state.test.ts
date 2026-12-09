import { describe, expect, it } from "vitest";
import type { Decision } from "./gen/Decision";
import type { Snapshot } from "./gen/Snapshot";
import { applyDelta } from "./state";

const decision = (id: string, impact: number): Decision => ({
  id,
  kind: "question",
  title: id,
  context: "",
  impact,
  impact_label: "",
  signal: "good",
  estimate_secs: 10,
  created_at: 0,
  action: "Répondre",
  objective: null,
  project: null,
  outside_envelope: false,
  detail: { kind: "permission", command: "", note: "", proposal: null },
});

const empty = (): Snapshot => ({
  seq: 1,
  hosts: [],
  projects: [],
  decisions: [],
  sessions: [],
  objectives: [],
  accounts: [],
  feed: [],
  delivered: [],
  periods: [],
  capacity: [],
  routines: [],
  settings: { autopilot: true, auto_switch: true, quiet_hours: null },
  language: "",
  offer: false,
});

describe("applyDelta", () => {
  it("orders decisions by impact", () => {
    const s = empty();
    applyDelta(s, { seq: 2, change: { op: "decision_upsert", value: decision("a", 1) } });
    applyDelta(s, { seq: 3, change: { op: "decision_upsert", value: decision("b", 5) } });
    expect(s.decisions.map((d) => d.id)).toEqual(["b", "a"]);
    expect(s.seq).toBe(3);
  });

  it("ignores an old delta and refuses a gap", () => {
    const s = empty();
    expect(applyDelta(s, { seq: 1, change: { op: "decision_remove", id: "x" } })).toBe(true);
    expect(applyDelta(s, { seq: 5, change: { op: "decision_remove", id: "x" } })).toBe(false);
    expect(s.seq).toBe(1);
  });

  it("merges an upsert into the object already there", () => {
    const s = empty();
    applyDelta(s, { seq: 2, change: { op: "decision_upsert", value: decision("a", 1) } });
    applyDelta(s, { seq: 3, change: { op: "decision_upsert", value: decision("b", 5) } });
    const a = s.decisions[1];
    const detail = a?.detail;
    applyDelta(s, { seq: 4, change: { op: "decision_upsert", value: { ...decision("a", 9), title: "A" } } });
    expect(s.decisions[0]).toBe(a);
    expect(s.decisions[0]?.detail).toBe(detail);
    expect(s.decisions.map((d) => [d.id, d.title])).toEqual([
      ["a", "A"],
      ["b", "b"],
    ]);
  });

  it("drops a project the registry no longer holds", () => {
    const s = empty();
    s.projects = [{ id: "/p/a" }, { id: "/p/b" }] as Snapshot["projects"];
    applyDelta(s, { seq: 2, change: { op: "project_remove", id: "/p/b" } });
    expect(s.projects.map((p) => p.id)).toEqual(["/p/a"]);
  });

  it("merges the settings in place", () => {
    const s = empty();
    s.settings = { autopilot: true, auto_switch: true, quiet_hours: null };
    const settings = s.settings;
    applyDelta(s, {
      seq: 2,
      change: { op: "settings_set", value: { autopilot: false, auto_switch: true, quiet_hours: null } },
    });
    expect(s.settings).toBe(settings);
    expect(s.settings.autopilot).toBe(false);
  });
});

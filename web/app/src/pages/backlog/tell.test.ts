import { describe, expect, it } from "vitest";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Command } from "../../gen/Command";
import { type Context, designate, type Plan, parse, plan } from "./tell";

const item = (
  id: string,
  title: string,
  status: BacklogItem["status"] = "todo",
  project = "/p/a",
): BacklogItem => ({
  id,
  project,
  title,
  status,
  milestone: null,
  rank: id,
  criteria: [],
  links: [],
  assignee: "agent",
  proof: null,
  updated_at: 0,
  done_at: null,
  after: [],
  parent: null,
  priority: "normal",
  estimate: null,
  labels: [],
  iteration: null,
  lane: null,
  fields: {},
  inferred: [],
  steps: [],
  spent_micro_usd: 0,
  batch: [],
  sheet: {
    goal: null,
    out_of_scope: [],
    assumptions: [],
    verify: null,
    subtasks: [],
    decisions: [],
    review: null,
    review_reason: null,
    budget_tokens: null,
    skills_used: [],
    framed_subtasks: null,
    framed_goal: null,
  },
});

const items = [
  item("aaaa", "Page de connexion"),
  item("bbbb", "Export CSV", "proposed"),
  item("cccc", "Mode sombre", "proposed"),
  item("dddd", "Facturation", "done"),
];

function setup() {
  const sent: Command[] = [];
  const ctx: Context = {
    items,
    projects: [{ id: "/p/a", name: "perso" }],
    scope: "",
    send: async (cmd) => {
      sent.push(cmd);
      return true;
    },
    reload: async () => [...items, item("eeee", "Nouveau truc")],
  };
  return { sent, ctx };
}

const ok = (p: Plan | { refusal: string }): Plan => {
  if ("refusal" in p) throw new Error(p.refusal);
  return p;
};

describe("parse", () => {
  it("reads the verb in French and English, and a sentence without verb creates", () => {
    expect(parse("Ajoute une page d'aide")).toEqual({ verb: "create", rest: "une page d'aide" });
    expect(parse("pause perso")).toEqual({ verb: "pause", rest: "perso" });
    expect(parse("mets en pause les proposés")).toEqual({ verb: "pause", rest: "les proposés" });
    expect(parse("Supprime #bbbb")).toEqual({ verb: "remove", rest: "#bbbb" });
    expect(parse("Export CSV en premier")).toEqual({ verb: "first", rest: "Export CSV" });
    expect(parse("Renomme Export CSV en Export Excel")).toEqual({
      verb: "rename",
      rest: "Export CSV",
      to: "Export Excel",
    });
    expect(parse("Faire le ménage")).toEqual({ verb: "create", rest: "Faire le ménage" });
    expect(parse("OK")?.verb).toBe("yes");
    expect(parse("plus tard")?.verb).toBe("later");
    expect(parse("   ")).toBeNull();
  });
});

describe("designate", () => {
  it("finds an id, a status, everything open, or the words of a title", () => {
    expect(designate("#aaaa", items).map((i) => i.id)).toEqual(["aaaa"]);
    expect(designate("les proposés", items).map((i) => i.id)).toEqual(["bbbb", "cccc"]);
    expect(designate("tout", items).map((i) => i.id)).toEqual(["aaaa", "bbbb", "cccc"]);
    expect(designate("connexion", items).map((i) => i.id)).toEqual(["aaaa"]);
    expect(designate("zzz", items)).toEqual([]);
  });
});

describe("plan", () => {
  it("creates and undoes by removing the new item", async () => {
    const { sent, ctx } = setup();
    const p = ok(plan(parse("ajoute Nouveau truc") as never, ctx));
    expect(p.preview).toEqual([]);
    await p.run();
    await p.undo();
    expect(sent).toEqual([
      { cmd: "backlog_create", project: "/p/a", title: "Nouveau truc", milestone: null },
      { cmd: "backlog_remove", id: "eeee" },
    ]);
  });

  it("previews a deletion and restores it on undo", async () => {
    const { sent, ctx } = setup();
    const p = ok(plan(parse("supprime les proposés") as never, ctx));
    expect(p.preview).toEqual(["Export CSV", "Mode sombre"]);
    await p.run();
    await p.undo();
    expect(sent.map((c) => c.cmd)).toEqual([
      "backlog_remove",
      "backlog_remove",
      "backlog_restore",
      "backlog_restore",
    ]);
  });

  it("pauses an item and a project, and puts the old status back", async () => {
    const { sent, ctx } = setup();
    const p = ok(plan(parse("pause connexion") as never, ctx));
    await p.run();
    await p.undo();
    ok(plan(parse("pause perso") as never, ctx));
    expect(sent).toEqual([
      { cmd: "backlog_set_status", id: "aaaa", status: "blocked" },
      { cmd: "backlog_set_status", id: "aaaa", status: "todo" },
    ]);
    const q = ok(plan(parse("pause perso") as never, ctx));
    await q.run();
    expect(sent.at(-1)).toEqual({ cmd: "set_project_pilot", project: "/p/a", enabled: false });
  });

  it("reorders one item and goes back to the neighbour it left", async () => {
    const { sent, ctx } = setup();
    const p = ok(plan(parse("Mode sombre en premier") as never, ctx));
    await p.run();
    await p.undo();
    expect(sent).toEqual([
      { cmd: "backlog_move", id: "cccc", before: "aaaa", after: null },
      { cmd: "backlog_move", id: "cccc", before: "dddd", after: null },
    ]);
  });

  it("refuses what it cannot do", () => {
    const { ctx } = setup();
    expect(plan(parse("monte connexion") as never, ctx)).toEqual({ refusal: "tell.already" });
    expect(plan(parse("monte les proposés") as never, ctx)).toEqual({ refusal: "tell.one" });
    expect(plan(parse("supprime zzz") as never, ctx)).toMatchObject({ refusal: "tell.none" });
    expect(plan(parse("ajoute x") as never, { ...ctx, projects: [] })).toEqual({
      refusal: "tell.which_project",
    });
  });
});

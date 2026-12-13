import { createRoot, mapArray } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { describe, expect, it } from "vitest";
import type { SessionDetail } from "./gen/SessionDetail";
import type { Step } from "./gen/Step";
import { applyDetailDelta, runsOf } from "./sessionState";

const empty = (): SessionDetail => ({
  seq: 1,
  head: {
    id: "s",
    title: "",
    state: "working",
    branch: "",
    project: "",
    ticket: null,
    context_pct: 0,
    cache_pct: 0,
    cost: "",
    budget_pct: null,
    model: "",
    account: "",
    permission: "ask",
    worktree: "",
    journal: "",
    host: "",
    auto_unavailable: null,
    version: "",
    standing: null,
    effort: null,
    sandbox: null,
  },
  turns: [{ id: "t", user: { text: "", at: 0, attachments: [] }, blocks: [], recap: null }],
  team: [],
  todos: [],
  files: [],
  context: { total_k: 0, free_k: 0, compaction_k: 0, groups: [], pins: [] },
  queued: [],
  waiting: null,
  mission: [],
  tasks: [],
  commands: [],
  history: [],
  models: [],
  asks: [],
  permissions: [],
  answered: [],
});

describe("applyDetailDelta", () => {
  it("appends then replaces a block", () => {
    const d = empty();
    applyDetailDelta(d, {
      seq: 2,
      change: { op: "block_set", turn: "t", index: 0, block: { block: "text", text: "a" } },
    });
    applyDetailDelta(d, {
      seq: 3,
      change: { op: "block_set", turn: "t", index: 0, block: { block: "text", text: "b" } },
    });
    expect(d.turns[0]?.blocks).toEqual([{ block: "text", text: "b" }]);
  });

  it("goes on with a text block from where the page stands, also when the page is ahead", () => {
    const d = empty();
    applyDetailDelta(d, {
      seq: 2,
      change: { op: "block_set", turn: "t", index: 0, block: { block: "text", text: "ab" } },
    });
    applyDetailDelta(d, {
      seq: 3,
      change: { op: "block_append", turn: "t", index: 0, from: 2, text: "é😀" },
    });
    expect(d.turns[0]?.blocks[0]).toEqual({ block: "text", text: "abé😀" });
    // a snapshot already held the end: the same append leaves the same text
    applyDetailDelta(d, {
      seq: 4,
      change: { op: "block_append", turn: "t", index: 0, from: 2, text: "é😀" },
    });
    expect(d.turns[0]?.blocks[0]).toEqual({ block: "text", text: "abé😀" });
  });

  it("goes on with the reasoning that streams", () => {
    const d = empty();
    const step: Step = {
      id: "thinking",
      kind: "reasoning",
      title: "Thinking",
      summary: null,
      added: null,
      removed: null,
      status: "running",
      body: [{ part: "text", text: "ab" }],
    };
    applyDetailDelta(d, {
      seq: 2,
      change: { op: "block_set", turn: "t", index: 0, block: { block: "step", step: structuredClone(step) } },
    });
    applyDetailDelta(d, { seq: 3, change: { op: "block_append", turn: "t", index: 0, from: 2, text: "c" } });
    const block = d.turns[0]?.blocks[0];
    expect(block?.block === "step" && block.step.body[0]).toEqual({ part: "text", text: "abc" });
  });

  it("keeps the identity of a block that streams, and of the head", () => {
    const d = empty();
    const text = (t: string, seq: number) =>
      applyDetailDelta(d, {
        seq,
        change: { op: "block_set", turn: "t", index: 0, block: { block: "text", text: t } },
      });
    text("a", 2);
    const turn = d.turns[0];
    const block = turn?.blocks[0];
    const head = d.head;
    text("ab", 3);
    applyDetailDelta(d, { seq: 4, change: { op: "head_set", head: { ...head, title: "x" } } });
    expect(d.turns[0]).toBe(turn);
    expect(d.turns[0]?.blocks[0]).toBe(block);
    expect(block).toEqual({ block: "text", text: "ab" });
    expect(d.head).toBe(head);
    expect(d.head.title).toBe("x");
  });

  it("mounts a streaming answer once, as the feed lays out the turn", () => {
    const mounts = new Map<string, number>();
    createRoot((dispose) => {
      const [store, set] = createStore({ d: empty() });
      const runs = runsOf();
      // What `<For each={runs(turn.blocks)}>` of the feed builds: one node per run.
      const nodes = mapArray(
        () => runs(store.d.turns[0]?.blocks ?? []),
        (run) => {
          const kind = run[0]?.block ?? "";
          mounts.set(kind, (mounts.get(kind) ?? 0) + 1);
          return run;
        },
      );
      const block = (index: number, block: object) =>
        set(
          produce((s) =>
            applyDetailDelta(s.d, {
              seq: s.d.seq + 1,
              change: { op: "block_set", turn: "t", index, block } as never,
            }),
          ),
        );
      block(0, { block: "intent", text: "go" });
      nodes();
      for (let i = 1; i <= 44; i++) {
        block(1, { block: "text", text: "word ".repeat(i) });
        nodes();
      }
      dispose();
    });
    expect(mounts.get("text")).toBe(1);
    expect(mounts.get("intent")).toBe(1);
  });

  it("replaces a block whose kind changes", () => {
    const d = empty();
    applyDetailDelta(d, {
      seq: 2,
      change: { op: "block_set", turn: "t", index: 0, block: { block: "text", text: "a" } },
    });
    const block = d.turns[0]?.blocks[0];
    applyDetailDelta(d, {
      seq: 3,
      change: { op: "block_set", turn: "t", index: 0, block: { block: "intent", text: "a" } },
    });
    expect(d.turns[0]?.blocks[0]).not.toBe(block);
  });

  it("turns the queue into the one message of the turn that merges it", () => {
    const d = empty();
    d.queued = [
      { id: 1, text: "then the docs", after_turn: true },
      { id: 2, text: "read @a.rs", after_turn: true },
    ];
    applyDetailDelta(d, { seq: 2, change: { op: "queued_set", queued: [] } });
    applyDetailDelta(d, {
      seq: 3,
      change: {
        op: "turn_add",
        turn: {
          id: "t2",
          user: { text: "then the docs\nread @a.rs", at: 3, attachments: [] },
          blocks: [],
          recap: null,
        },
      },
    });
    expect(d.queued).toEqual([]);
    expect(d.turns.map((t) => t.user.text)).toEqual(["", "then the docs\nread @a.rs"]);
  });

  it("refuses a gap", () => {
    const d = empty();
    expect(applyDetailDelta(d, { seq: 5, change: { op: "waiting_set", waiting: null } })).toBe(false);
  });
});

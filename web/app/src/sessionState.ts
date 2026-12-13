import type { Block } from "./gen/Block.ts";
import type { DetailChange } from "./gen/DetailChange.ts";
import type { DetailDelta } from "./gen/DetailDelta.ts";
import type { SessionDetail } from "./gen/SessionDetail.ts";
import { put } from "./state.ts";

/**
 * Applies one change of the session stream in place (a store draft on the client, a plain object in
 * the dev daemon). Values are merged, not replaced: what did not change keeps its identity, so the
 * page does not rebuild a block that streams.
 */
export function applyDetailChange(d: SessionDetail, c: DetailChange): void {
  switch (c.op) {
    case "turn_add":
      d.turns.push(c.turn);
      break;
    case "turns_cut": {
      const at = d.turns.findIndex((t) => t.id === c.from);
      if (at >= 0) d.turns.splice(at);
      break;
    }
    case "block_set": {
      const turn = d.turns.find((t) => t.id === c.turn);
      if (!turn) break;
      if (c.index >= turn.blocks.length) turn.blocks.push(c.block);
      else put(turn.blocks, c.index, c.block);
      break;
    }
    case "block_append": {
      const block = d.turns.find((t) => t.id === c.turn)?.blocks[c.index];
      if (block?.block === "text") block.text = block.text.slice(0, c.from) + c.text;
      else if (block?.block === "step" && block.step.body[0]?.part === "text") {
        const part = block.step.body[0];
        part.text = part.text.slice(0, c.from) + c.text;
      }
      break;
    }
    case "recap_set": {
      const turn = d.turns.find((t) => t.id === c.turn);
      if (turn) put(turn, "recap", c.recap);
      break;
    }
    case "head_set":
      put(d, "head", c.head);
      break;
    case "team_set":
      put(d, "team", c.team);
      break;
    case "todos_set":
      put(d, "todos", c.todos);
      break;
    case "files_set":
      put(d, "files", c.files);
      break;
    case "context_set":
      put(d, "context", c.context);
      break;
    case "queued_set":
      put(d, "queued", c.queued);
      break;
    case "waiting_set":
      put(d, "waiting", c.waiting);
      break;
    case "pulse_set":
      put(d, "pulse", c.pulse ?? undefined);
      break;
    case "asks_set":
      put(d, "asks", c.asks);
      break;
    case "answered_set":
      put(d, "answered", c.answered);
      break;
    case "permissions_set":
      put(d, "permissions", c.permissions);
      break;
    case "diff_set":
      put(d, "diff", c.diff);
      break;
    case "mission_set":
      put(d, "mission", c.mission);
      break;
    case "tasks_set":
      put(d, "tasks", c.tasks);
      break;
    case "commands_set":
      put(d, "commands", c.commands);
      break;
    case "history_set":
      put(d, "history", c.history);
      break;
    case "story_set":
      put(d, "story", c.story);
      break;
    case "progress_set":
      put(d, "progress", c.progress);
      break;
    // A notice with no turn to hold it is shown by the page, never kept.
    case "notice":
      break;
  }
}

/** Returns false when a delta does not follow the state: the caller then fetches a new snapshot. */
export function applyDetailDelta(d: SessionDetail, delta: DetailDelta): boolean {
  if (delta.seq <= d.seq) return true;
  if (delta.seq !== d.seq + 1) return false;
  applyDetailChange(d, delta.change);
  d.seq = delta.seq;
  return true;
}

/**
 * How a block joins its neighbours in the feed: tool calls that went well (or still run) share one grey line,
 * edits share one card; a failure, a text or any other block stands alone.
 */
export const groupOf = (b: Block): "tools" | "edits" | null =>
  b.block !== "step" || b.step.status === "failed" ? null : b.step.kind === "edit" ? "edits" : "tools";

const same = (a: Block[], b: Block[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/**
 * The blocks of a turn as the page lays them out: consecutive tool calls brought together, consecutive edits
 * too, every other block alone. A run whose blocks are the same keeps its array, so `<For>` keeps its
 * node: a block that streams is updated in place, not built again at each piece.
 */
export function runsOf(): (blocks: Block[]) => Block[][] {
  let prev: Block[][] = [];
  return (blocks) => {
    const out: Block[][] = [];
    for (const b of blocks) {
      const last = out.at(-1);
      const group = groupOf(b);
      if (last && group && group === groupOf(last[0] as Block)) last.push(b);
      else out.push([b]);
    }
    const before = new Map(prev.map((run) => [run[0], run]));
    prev = out.map((run) => {
      const was = before.get(run[0]);
      return was && same(was, run) ? was : run;
    });
    return prev;
  };
}

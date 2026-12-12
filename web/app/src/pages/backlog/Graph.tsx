import { createMemo, createSignal, For, Show } from "solid-js";
import type { BacklogItem } from "../../gen/BacklogItem";
import { type Key, t } from "../../i18n";
import { Empty } from "../../ui/Empty";
import { buildGraph, type GraphNode, indented, type NodeState } from "./graph";

const W = 220;
const H = 60;
const STEP_H = 22;
const GAP_X = 64;
const GAP_Y = 16;

const STATE: Record<NodeState, Key> = {
  todo: "wg.todo",
  doing: "wg.doing",
  turn: "wg.turn",
  blocked: "wg.blocked",
  done: "wg.done",
};

/** The tickets as a graph of what waits for what; a ticket unfolds into the steps of the pilot. A phone gets an indented list. */
export default function Graph(props: { items: BacklogItem[]; open: (i: BacklogItem) => void }) {
  const graph = createMemo(() => buildGraph(props.items));
  const [unfolded, setUnfolded] = createSignal<Set<string>>(new Set());
  const toggle = (id: string) =>
    setUnfolded((s) => {
      const n = new Set(s);
      if (!n.delete(id)) n.add(id);
      return n;
    });
  const heightOf = (n: GraphNode) =>
    H + (unfolded().has(n.item.id) ? Math.max(1, n.item.steps.length) * STEP_H + 8 : 0);

  const layout = createMemo(() => {
    const ys = new Map<number, number>();
    const at = new Map<string, { x: number; y: number; h: number }>();
    for (const n of graph().nodes) {
      const y = ys.get(n.depth) ?? 0;
      const h = heightOf(n);
      at.set(n.item.id, { x: n.depth * (W + GAP_X), y, h });
      ys.set(n.depth, y + h + GAP_Y);
    }
    const cols = Math.max(0, ...graph().nodes.map((n) => n.depth)) + 1;
    return { at, width: cols * (W + GAP_X) - GAP_X, height: Math.max(0, ...ys.values()) };
  });
  const edges = createMemo(() =>
    graph().nodes.flatMap((n) =>
      n.deps.map((d) => {
        const a = layout().at.get(d);
        const b = layout().at.get(n.item.id);
        const crit = n.critical && !!graph().nodes.find((x) => x.item.id === d)?.critical;
        return a && b ? { a, b, crit, held: n.held } : null;
      }),
    ),
  );
  const steps = (n: GraphNode) => {
    const s = n.item.steps;
    const run = s.findIndex((x) => x.state === "running" || x.state === "waiting_decision");
    return run < 0 ? null : t("wg.step", { n: run + 1, total: s.length, what: s[run]?.title ?? "" });
  };
  const ready = () => graph().nodes.filter((n) => n.ready).length;

  const Node = (p: { n: GraphNode }) => (
    <div
      class={`gr-node ${p.n.state}`}
      classList={{ crit: p.n.critical, held: p.n.held, ready: p.n.ready }}
      data-item={p.n.item.id}
    >
      <div class="gr-top">
        <span class={`wk-st ${p.n.state === "turn" ? "you" : p.n.state}`} aria-hidden="true" />
        <button type="button" class="gr-title" onClick={() => props.open(p.n.item)}>
          {p.n.item.title}
        </button>
        <Show when={p.n.item.steps.length > 0}>
          <button
            type="button"
            class="gr-fold"
            aria-expanded={unfolded().has(p.n.item.id)}
            aria-label={t("wg.steps")}
            onClick={() => toggle(p.n.item.id)}
          >
            {p.n.item.steps.filter((s) => s.state === "done").length}/{p.n.item.steps.length}
          </button>
        </Show>
      </div>
      <div class="gr-sub muted">
        {steps(p.n) ?? t(STATE[p.n.state])}
        <Show when={p.n.ready}> · {t("wg.ready")}</Show>
        <Show when={p.n.held}> · {t("wg.held")}</Show>
      </div>
      <Show when={unfolded().has(p.n.item.id)}>
        <ol class="gr-steps">
          <For each={p.n.item.steps}>{(s) => <li class={`gr-step ${s.state}`}>{s.title}</li>}</For>
        </ol>
      </Show>
    </div>
  );

  return (
    <Show when={graph().nodes.length > 0} fallback={<Empty icon="kanban" text={t("wg.none")} />}>
      <p class="gr-legend muted">
        <Show when={graph().criticalDays > 0}>{t("wg.critical", { n: graph().criticalDays })} · </Show>
        {t("wg.parallel", { n: ready() })}
      </p>
      <div class="gr-d" data-content>
        <div class="gr-canvas" style={{ width: `${layout().width}px`, height: `${layout().height}px` }}>
          <svg class="gr-edges" width={layout().width} height={layout().height} aria-hidden="true">
            <For each={edges()}>
              {(e) =>
                e && (
                  <path
                    classList={{ crit: e.crit, held: e.held }}
                    d={`M${e.a.x + W} ${e.a.y + H / 2} C${e.a.x + W + GAP_X / 2} ${e.a.y + H / 2} ${e.b.x - GAP_X / 2} ${e.b.y + H / 2} ${e.b.x} ${e.b.y + H / 2}`}
                  />
                )
              }
            </For>
          </svg>
          <For each={graph().nodes}>
            {(n) => {
              const pos = () => layout().at.get(n.item.id);
              return (
                <div
                  class="gr-at"
                  style={{ left: `${pos()?.x ?? 0}px`, top: `${pos()?.y ?? 0}px`, width: `${W}px` }}
                >
                  <Node n={n} />
                </div>
              );
            }}
          </For>
        </div>
      </div>
      <ul class="gr-m">
        <For each={indented(graph())}>
          {(r) => (
            <li style={{ "padding-left": `${r.level * 16}px` }}>
              <Node n={r.node} />
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

import { createMemo, createSignal, For, Show } from "solid-js";
import { send, state } from "../../data";
import { resolve } from "../../decisions";
import { stepCount, stepTitle } from "../../doing/rules";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import { type Key, t } from "../../i18n";
import { navigate } from "../../router";
import { toast } from "../../ui";
import { Empty } from "../../ui/Empty";
import { plainText } from "../session/md";
import { buildGraph, type GraphNode, indented, type NodeState } from "./graph";
import { waitsFor } from "./story";

const W = 280;
/** A card: its title on up to two lines, then the line that says where it is. */
const H = 76;
const STEP_H = 22;
const GAP_X = 64;
const GAP_Y = 16;
const BAND_HEAD = 28;
const BAND_GAP = 24;

const STATE: Record<NodeState, Key> = {
  todo: "wg.todo",
  doing: "wg.doing",
  turn: "wg.turn",
  blocked: "wg.blocked",
  done: "wg.done",
};

/** The tickets as a graph of what waits for what, in one band per milestone; a ticket unfolds into the steps of the pilot. A phone gets an indented list. */
export default function Graph(props: {
  items: BacklogItem[];
  milestones: BacklogMilestone[];
  open: (i: BacklogItem) => void;
}) {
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

  /** Each milestone a band, in roadmap order, the tickets without one last; columns stay shared across bands. */
  const layout = createMemo(() => {
    const keyOf = (i: BacklogItem) => (i.milestone ? `${i.project}/${i.milestone}` : "");
    const order = props.milestones.map((m) => `${m.project}/${m.id}`);
    const keys = [...new Set(graph().nodes.map((n) => keyOf(n.item)))].sort((a, b) => {
      const ia = a === "" ? Number.MAX_SAFE_INTEGER : order.indexOf(a) + 1 || order.length + 1;
      const ib = b === "" ? Number.MAX_SAFE_INTEGER : order.indexOf(b) + 1 || order.length + 1;
      return ia - ib || (a < b ? -1 : 1);
    });
    const titled = keys.length > 1 || keys[0] !== "";
    const at = new Map<string, { x: number; y: number; h: number }>();
    const bands: { title: string; y: number; h: number }[] = [];
    let top = 0;
    for (const k of keys) {
      const head = titled ? BAND_HEAD : 0;
      const ys = new Map<number, number>();
      for (const n of graph().nodes) {
        if (keyOf(n.item) !== k) continue;
        const y = ys.get(n.depth) ?? 0;
        const h = heightOf(n);
        at.set(n.item.id, { x: n.depth * (W + GAP_X), y: top + head + y, h });
        ys.set(n.depth, y + h + GAP_Y);
      }
      const h = head + Math.max(0, ...ys.values());
      const m = props.milestones.find((x) => `${x.project}/${x.id}` === k);
      if (titled)
        bands.push({
          title: k === "" ? t("wg.no_milestone") : (m?.title ?? k.split("/")[1] ?? k),
          y: top,
          h,
        });
      top += h + (titled ? BAND_GAP : 0);
    }
    const cols = Math.max(0, ...graph().nodes.map((n) => n.depth)) + 1;
    return {
      at,
      bands,
      width: cols * (W + GAP_X) - GAP_X,
      height: Math.max(0, top - (titled ? BAND_GAP : 0)),
    };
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
  /** One link per pair of a batch, drawn on the left side of the cards. */
  const batchLinks = createMemo(() =>
    graph().nodes.flatMap((n) =>
      n.batch
        .filter((b) => b > n.item.id)
        .map((b) => {
          const a = layout().at.get(n.item.id);
          const c = layout().at.get(b);
          return a && c ? { a, c } : null;
        }),
    ),
  );
  const steps = (n: GraphNode) => {
    const s = n.item.steps;
    const run = s.findIndex((x) => x.state === "running" || x.state === "waiting_decision");
    return run < 0 ? null : t("wg.step", { n: run + 1, what: stepTitle(s[run]?.title ?? "") });
  };
  /** What a card says under its title, in words: its step at work, what it waits for, else its state. */
  const sub = (n: GraphNode) => {
    const waits = n.state === "done" ? [] : waitsFor(n.item, props.items);
    return steps(n) ?? (waits[0] ? t("wl.waits", { what: plainText(waits[0]) }) : t(STATE[n.state]));
  };
  /** Drawing an arrow from one ticket to another: the second then waits for the first, undoable for 30 s. */
  const [drag, setDrag] = createSignal<{ from: BacklogItem; x: number; y: number } | null>(null);
  const link = async (from: BacklogItem, to: BacklogItem) => {
    if (from.id === to.id || to.after.includes(from.id) || from.project !== to.project) return;
    const was = to.after;
    const go = (after: string[]) => send({ cmd: "backlog_set_after", project: to.project, id: to.id, after });
    if (!(await go([...was, from.id]))) return;
    toast(t("wg.linked", { a: plainText(to.title), b: plainText(from.title) }), {
      ms: 30_000,
      undo: () => void go(was).then((ok) => ok && toast(t("kb.undone"))),
    });
  };
  const startDrag = (from: BacklogItem, e: PointerEvent) => {
    e.preventDefault();
    setDrag({ from, x: e.clientX, y: e.clientY });
    const move = (m: PointerEvent) => setDrag({ from, x: m.clientX, y: m.clientY });
    const up = (u: PointerEvent) => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      setDrag(null);
      const id = document.elementFromPoint(u.clientX, u.clientY)?.closest<HTMLElement>("[data-item]")
        ?.dataset.item;
      const to = props.items.find((i) => i.id === id);
      if (to) void link(from, to);
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
  };
  /** The merge a waiting step asks for, settled from the node with the same answer as the decision card. */
  const mergeOf = (session: string | null) =>
    session
      ? state.decisions.find(
          (d) => d.detail.kind === "merge" && (d.session === session || d.detail.session === session),
        )
      : undefined;
  const ready = () => graph().nodes.filter((n) => n.ready).length;
  /** One sentence on what can go now; while some run, what waits waits for them, not on nothing; nothing when all that
   * is left is under way. */
  const legend = () => {
    const n = ready();
    if (n === 1) return t("wg.ready_one");
    if (n > 1) return t("wg.ready_n", { n });
    if (!graph().nodes.some((x) => x.state === "todo")) return null;
    const running = graph().nodes.filter((x) => x.state === "doing").length;
    return running > 0 ? t("wg.ready_after", { n: running }) : t("wg.ready_none");
  };

  const Node = (p: { n: GraphNode }) => (
    <div
      class={`gr-node ${p.n.state}`}
      classList={{ crit: p.n.critical, held: p.n.held, ready: p.n.ready }}
      data-item={p.n.item.id}
    >
      <div class="gr-top">
        <span class={`wk-st ${p.n.state === "turn" ? "you" : p.n.state}`} aria-hidden="true" />
        <button
          type="button"
          class="gr-title"
          title={plainText(p.n.item.title)}
          onClick={() => props.open(p.n.item)}
        >
          {plainText(p.n.item.title)}
        </button>
        <Show when={stepCount(p.n.item)}>
          {(c) => (
            <button
              type="button"
              class="gr-fold"
              aria-expanded={unfolded().has(p.n.item.id)}
              aria-label={t("wg.steps")}
              title={t("wk.steps_title", { n: c().done, of: c().of })}
              onClick={() => toggle(p.n.item.id)}
            >
              {c().done}/{c().of}
            </button>
          )}
        </Show>
        <Show when={p.n.state !== "done"}>
          <button
            type="button"
            class="gr-link"
            title={t("wg.link")}
            aria-label={t("wg.link")}
            onPointerDown={(e) => startDrag(p.n.item, e)}
          >
            →
          </button>
        </Show>
      </div>
      <div class="gr-sub muted" title={sub(p.n)}>
        {sub(p.n)}
        <Show when={p.n.ready}> · {t("wg.ready")}</Show>
      </div>
      <Show when={unfolded().has(p.n.item.id)}>
        <ol class="gr-steps">
          <For each={p.n.item.steps}>
            {(s) => (
              <li class={`gr-step ${s.state}`}>
                <Show when={s.session} fallback={stepTitle(s.title)}>
                  {(sid) => (
                    <button
                      type="button"
                      class="gr-step-go"
                      title={t(s.state === "waiting_decision" ? "wg.answer" : "wg.open_step")}
                      onClick={() => navigate(`/session?s=${sid()}`)}
                    >
                      {stepTitle(s.title)}
                      <Show when={s.state === "waiting_decision"}> · {t("wg.answer")}</Show>
                    </button>
                  )}
                </Show>
                <Show when={s.state === "waiting_decision" && mergeOf(s.session)}>
                  {(d) => (
                    <button
                      type="button"
                      class="gr-step-merge"
                      title={t("wg.merge_why")}
                      onClick={() => resolve([d()], "merge")}
                    >
                      {t("merge.merge")}
                    </button>
                  )}
                </Show>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </div>
  );

  return (
    <Show when={graph().nodes.length > 0} fallback={<Empty icon="kanban" text={t("wg.none")} />}>
      <Show when={legend()}>{(text) => <p class="gr-legend muted">{text()}</p>}</Show>
      <div class="gr-d" data-content>
        <div class="gr-canvas" style={{ width: `${layout().width}px`, height: `${layout().height}px` }}>
          <For each={layout().bands}>
            {(b) => (
              <div class="gr-band" style={{ top: `${b.y}px`, height: `${b.h}px` }}>
                <span class="gr-band-t muted">{b.title}</span>
              </div>
            )}
          </For>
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
            <For each={batchLinks()}>
              {(l) =>
                l && (
                  <path
                    class="batch"
                    d={`M${l.a.x} ${l.a.y + H / 2} C${l.a.x - GAP_X / 3} ${l.a.y + H / 2} ${l.c.x - GAP_X / 3} ${l.c.y + H / 2} ${l.c.x} ${l.c.y + H / 2}`}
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
      <Show when={drag()}>
        {(d) => (
          <div class="gr-drag" style={{ left: `${d().x + 8}px`, top: `${d().y + 8}px` }}>
            {t("wg.link_from", { title: plainText(d().from.title) })}
          </div>
        )}
      </Show>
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

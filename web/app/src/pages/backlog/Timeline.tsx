import { createMemo, createSignal, For, Show } from "solid-js";
import { plainDate, projectName } from "../../format";
import type { BacklogHealth } from "../../gen/BacklogHealth";
import type { BacklogItem } from "../../gen/BacklogItem";
import { type Key, t } from "../../i18n";
import { project } from "../../router";
import { Progress } from "../../ui/Progress";
import {
  type Arrow,
  arrows,
  criticalPath,
  type Dated,
  remaining,
  type Span,
  spanOf,
  ZOOMS,
  type Zoom,
} from "./timeline";

const HEALTH: Record<BacklogHealth, Key> = {
  green: "rm.health_green",
  amber: "rm.health_amber",
  red: "rm.health_red",
};

function Dot(props: { m: Dated }) {
  return (
    <Show when={props.m.health}>
      {(h) => <i class={`rm-health ${h()}`} role="img" aria-label={t(HEALTH[h()])} title={t(HEALTH[h()])} />}
    </Show>
  );
}

const ROW = 40;
const SUB = 28;
const HEAD = 28;
const BANDS: { from: number; to: number; label: Key }[] = [
  { from: 0, to: 30, label: "rm.now" },
  { from: 30, to: 60, label: "rm.next" },
  { from: 60, to: 120, label: "rm.later" },
];
const ZOOM_LABEL: Record<Zoom, Key> = { week: "wk.week", month: "wk.month", quarter: "wk.quarter" };

const dateOf = (days: number) => {
  const d = new Date();
  d.setHours(12, 0, 0, 0);
  d.setDate(d.getDate() + days);
  return plainDate(d.getTime() / 1000);
};

interface Props {
  milestones: Dated[];
  items: BacklogItem[];
  /** The longest chain is drawn thick, the rest fades. */
  critical: boolean;
  /** Phone: a vertical list with a mini bar; the real frise is behind "Avancé". */
  compact: boolean;
}

export default function Timeline(props: Props) {
  const today = Date.now();
  const [zoom, setZoom] = createSignal<Zoom>("month");
  const [open, setOpen] = createSignal<Set<string>>(new Set());
  const toggle = (id: string) =>
    setOpen((o) => {
      const n = new Set(o);
      if (!n.delete(id)) n.add(id);
      return n;
    });

  const spans = createMemo(() => props.milestones.map((m) => spanOf(m, today)));
  const links = createMemo(() => arrows(spans()));
  const critical = createMemo(
    () =>
      new Set(
        criticalPath(spans().map((s) => ({ id: s.m.id, after: s.m.after ?? [], weight: remaining(s) }))),
      ),
  );
  const dated = () => props.milestones.some((m) => m.due || m.start);
  const first = () => Math.min(-7, ...spans().map((s) => s.from)) - 2;
  const last = () => Math.max(...spans().map((s) => s.to), 30) + 7;
  const px = () => ZOOMS[zoom()];
  const x = (d: number) => (d - first()) * px();
  /** The room after the last bar holds its date. */
  const width = () => x(last()) + 64;

  const itemsOf = (m: Dated) =>
    props.items.filter((i) => i.project === m.project && i.milestone === m.id && i.status !== "proposed");
  const rowsOf = (s: Span) => (open().has(s.m.id) ? itemsOf(s.m).length : 0);
  /** Top of the milestone row, and the centre line of its bar. */
  const top = (index: number) =>
    HEAD +
    spans()
      .slice(0, index)
      .reduce((sum, s) => sum + ROW + rowsOf(s) * SUB, 0);
  const height = () => top(spans().length);
  const centre = (id: string) => {
    const at = spans().findIndex((s) => s.m.id === id);
    return top(at) + ROW / 2;
  };
  const span = (id: string) => spans().find((s) => s.m.id === id) as Span;
  const arrow = (a: Arrow) => {
    const x1 = x(span(a.from).to);
    const x2 = x(span(a.to).from);
    const y1 = centre(a.from);
    const y2 = centre(a.to);
    return `M${x1} ${y1}h6V${y2}H${Math.max(x2, x1 + 6)}`;
  };
  const faded = (id: string) => props.critical && !critical().has(id);
  const pct = (m: Dated) => (m.total ? (m.done / m.total) * 100 : 0);
  const dueText = (m: Dated) =>
    m.due ? t("rm.due", { date: plainDate(Date.parse(`${m.due}T12:00:00`) / 1000) }) : t("rm.no_due");

  return (
    <Show
      when={!props.compact}
      fallback={
        <ul class="tl-list" data-content>
          <For each={props.milestones}>
            {(m) => (
              <li class="tl-li">
                <b class="rm-title">
                  <Dot m={m} />
                  {m.title}
                </b>
                <Show when={!project()}>
                  <small class="muted">{projectName(m.project)}</small>
                </Show>
                <Progress
                  pct={pct(m)}
                  status={m.total > 0 && m.done === m.total ? "done" : "run"}
                  label={t("rm.progress", { title: m.title })}
                />
                <span class="muted tl-meta">
                  {t("rm.items", { done: m.done, total: m.total })} · {dueText(m)}
                </span>
                <Show when={m.health_note}>{(note) => <p class="rm-note muted">{note()}</p>}</Show>
              </li>
            )}
          </For>
        </ul>
      }
    >
      <div class="tl" data-content>
        <div class="tl-zoom seg" role="group" aria-label={t("wk.zoom")}>
          <For each={Object.keys(ZOOMS) as Zoom[]}>
            {(z) => (
              <button type="button" aria-pressed={zoom() === z} onClick={() => setZoom(z)}>
                {t(ZOOM_LABEL[z])}
              </button>
            )}
          </For>
        </div>
        <div class="tl-wrap">
          <div class="tl-names" style={{ "padding-top": `${HEAD}px` }}>
            <For each={spans()}>
              {(s) => (
                <div class="tl-name-group">
                  <button
                    type="button"
                    class="tl-name"
                    aria-expanded={open().has(s.m.id)}
                    style={{ height: `${ROW}px` }}
                    onClick={() => toggle(s.m.id)}
                  >
                    <span class="tl-caret" aria-hidden="true">
                      {open().has(s.m.id) ? "▾" : "▸"}
                    </span>
                    <Dot m={s.m} />
                    <span class="tl-label">{s.m.title}</span>
                  </button>
                  <Show when={open().has(s.m.id)}>
                    <For each={itemsOf(s.m)}>
                      {(i) => (
                        <div class="tl-item muted" style={{ height: `${SUB}px` }}>
                          {i.title}
                        </div>
                      )}
                    </For>
                  </Show>
                </div>
              )}
            </For>
          </div>
          <div class="tl-scroll">
            <svg class="tl-svg" width={width()} height={height() + 8} role="img" aria-label={t("nav.work")}>
              <defs>
                <marker id="tl-head" markerWidth="6" markerHeight="6" refX="5" refY="3" orient="auto">
                  <path d="M0 0L6 3L0 6z" fill="currentColor" />
                </marker>
              </defs>
              <Show when={!dated()}>
                <For each={BANDS}>
                  {(b) => (
                    <g class="tl-band">
                      <rect x={x(b.from)} y="0" width={(b.to - b.from) * px()} height={height() + 8} />
                      <text x={x(b.from) + 8} y="18">
                        {t(b.label)}
                      </text>
                    </g>
                  )}
                </For>
              </Show>
              <line class="tl-today" x1={x(0)} x2={x(0)} y1="0" y2={height() + 8} />
              <text class="tl-today-label" x={x(0) + 6} y="18">
                {t("wk.today")}
              </text>
              <For each={links()}>
                {(a) => (
                  <path
                    class="tl-arrow"
                    classList={{
                      back: a.backwards,
                      crit: props.critical && critical().has(a.from) && critical().has(a.to),
                      fade: props.critical && !(critical().has(a.from) && critical().has(a.to)),
                    }}
                    d={arrow(a)}
                    marker-end="url(#tl-head)"
                  />
                )}
              </For>
              <For each={spans()}>
                {(s, i) => (
                  <g
                    class="tl-bar"
                    classList={{ crit: props.critical && critical().has(s.m.id), fade: faded(s.m.id) }}
                  >
                    <title>{`${s.m.title} · ${dueText(s.m)} · ${t("rm.items", { done: s.m.done, total: s.m.total })}`}</title>
                    <rect
                      class="tl-track"
                      x={x(s.from)}
                      y={top(i()) + 10}
                      width={(s.to - s.from) * px()}
                      height={ROW - 20}
                      rx="4"
                    />
                    <rect
                      class="tl-fill"
                      x={x(s.from)}
                      y={top(i()) + 10}
                      width={((s.to - s.from) * px() * pct(s.m)) / 100}
                      height={ROW - 20}
                      rx="4"
                    />
                    <text class="tl-date" x={x(s.to) + 8} y={top(i()) + ROW / 2 + 4}>
                      {s.m.due ? dateOf(s.to) : ""}
                    </text>
                    <Show when={open().has(s.m.id)}>
                      <For each={itemsOf(s.m)}>
                        {(item, n) => (
                          <rect
                            class="tl-sub"
                            classList={{ done: item.status === "done" }}
                            x={x(s.from)}
                            y={top(i()) + ROW + n() * SUB + 9}
                            width={(s.to - s.from) * px()}
                            height={SUB - 18}
                            rx="3"
                          />
                        )}
                      </For>
                    </Show>
                  </g>
                )}
              </For>
            </svg>
          </div>
        </div>
      </div>
    </Show>
  );
}

import { createMemo, createResource, For, Show } from "solid-js";
import { duration, plainDate } from "../../format";
import type { BacklogMetrics } from "../../gen/BacklogMetrics";
import { t } from "../../i18n";
import { http } from "../../net";

const W = 300;
const H = 90;

/** The flow of the items a filter keeps: a big number, the burn-up and the weeks, in plain SVG. */
export async function loadMetrics(project: string, filter: string): Promise<BacklogMetrics | null> {
  try {
    const res = await http(
      `/api/backlog/metrics?p=${encodeURIComponent(project)}&filter=${encodeURIComponent(filter)}`,
      undefined,
      { background: true },
    );
    return res.ok ? ((await res.json()) as BacklogMetrics) : null;
  } catch {
    return null;
  }
}

/** The points of a curve over `n` days, in the box of the chart, from 0 to `top`. */
export function curve(values: number[], top: number): string {
  const step = values.length > 1 ? W / (values.length - 1) : 0;
  return values
    .map((v, i) => `${(i * step).toFixed(1)},${(H - (top > 0 ? (v / top) * H : 0)).toFixed(1)}`)
    .join(" ");
}

export function Charts(props: { m: BacklogMetrics }) {
  const top = createMemo(() => Math.max(1, ...props.m.burnup.map((b) => b.total)));
  const weeks = createMemo(() => Math.max(1, ...props.m.velocity.map((v) => v.done)));
  const forecast = () => props.m.forecast;
  return (
    <div class="flow">
      <b class="flow-big">{t("flow.big", { done: props.m.done, total: props.m.total })}</b>
      <span class="muted">
        {forecast() && props.m.done < props.m.total
          ? t("flow.forecast", { date: plainDate(Date.parse(`${forecast()}T12:00:00`) / 1000) })
          : props.m.done < props.m.total
            ? t("flow.no_forecast")
            : ""}
      </span>
      <svg
        class="flow-svg"
        viewBox={`0 0 ${W} ${H}`}
        role="img"
        aria-label={t("flow.burnup")}
        preserveAspectRatio="none"
      >
        <polyline
          class="flow-total"
          points={curve(
            props.m.burnup.map((b) => b.total),
            top(),
          )}
        />
        <polyline
          class="flow-done"
          points={curve(
            props.m.burnup.map((b) => b.done),
            top(),
          )}
        />
      </svg>
      <svg
        class="flow-svg"
        viewBox={`0 0 ${W} ${H}`}
        role="img"
        aria-label={t("flow.velocity")}
        preserveAspectRatio="none"
      >
        <For each={props.m.velocity}>
          {(v, i) => {
            const w = W / props.m.velocity.length;
            const h = (v.done / weeks()) * H;
            return <rect class="flow-bar" x={i() * w + 2} y={H - h} width={w - 4} height={h} />;
          }}
        </For>
      </svg>
      <span class="muted">{t("flow.per_week", { n: props.m.per_week.toFixed(1) })}</span>
      <Show when={props.m.cycle_median_secs !== null && props.m.cycle_p85_secs !== null}>
        <span class="muted">
          {t("flow.cycle", {
            median: duration(props.m.cycle_median_secs ?? 0),
            p85: duration(props.m.cycle_p85_secs ?? 0),
          })}
        </span>
      </Show>
    </div>
  );
}

/** The flow of one milestone, read when it is shown. */
export default function Flow(props: { project: string; milestone: string }) {
  const [metrics] = createResource(
    () => ({ p: props.project, f: `milestone:${props.milestone}` }),
    (k) => loadMetrics(k.p, k.f),
  );
  return (
    <Show when={metrics.state === "ready"}>
      <Show when={metrics()} fallback={<span class="muted">{t("flow.error")}</span>}>
        {(m) => <Charts m={m()} />}
      </Show>
    </Show>
  );
}

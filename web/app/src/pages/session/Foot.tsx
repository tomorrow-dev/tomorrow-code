import { createResource, For, Show } from "solid-js";
import { state } from "../../data";
import type { QuotaPace } from "../../gen/QuotaPace";
import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { http } from "../../net";
import { href } from "../../router";
import { statusKey } from "./context";

/** Amber from 70 %, orange from 85 %, red from 95 %, as the footer of the TUI. */
export const gaugeLevel = (pct: number) => (pct >= 95 ? "bad" : pct >= 85 ? "hot" : pct >= 70 ? "warn" : "");

function hour(epoch: number) {
  return new Date(epoch * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

function Gauge(props: { label: string; pct: number; mark?: number; note?: string }) {
  return (
    <span class={`gauge ${gaugeLevel(props.pct)}`} title={props.note}>
      {props.label}
      <span class="bar">
        <i style={{ width: `${Math.min(100, props.pct)}%` }} />
        <Show when={props.mark !== undefined}>
          <b class="mark" style={{ left: `${Math.min(100, props.mark ?? 0)}%` }} />
        </Show>
      </span>
      <b>{props.pct} %</b>
      <Show when={props.note}>
        <small>{props.note}</small>
      </Show>
    </span>
  );
}

const paceNote = (q: QuotaPace) =>
  q.limit_at !== null && q.limit_at > 0 ? `${t("session.limit_at")} ${hour(q.limit_at)}` : undefined;

/** `/usage`: each window of the subscription with the use, the expected pace and the limit date. */
export function UsageCard(props: { quota: QuotaPace[] }) {
  return (
    <div class="usage-card">
      <For each={props.quota} fallback={<small>{t("session.usage.none")}</small>}>
        {(q) => (
          <div>
            <Gauge label={q.window} pct={q.used_pct} mark={q.expected_pct} note={paceNote(q)} />
            <small>
              {t("session.usage.expected")} {q.expected_pct} % · {t("session.usage.reset")} {hour(q.reset)}
            </small>
          </div>
        )}
      </For>
    </div>
  );
}

/** The first line of the user's `statusLine` command for the session; empty without one. */
async function statusLine(key: string): Promise<string> {
  const id = key.split("|")[0] ?? "";
  const res = await http(`/api/statusline?id=${encodeURIComponent(id)}`, undefined, {
    background: true,
  }).catch(() => null);
  return res?.status === 200 ? await res.text() : "";
}

/** A window of the subscription shows in the foot past this share; `/usage` always has them. */
const QUOTA_SHOWN = 75;

/** The foot of the input, on one line: mode, model, context and the user's statusLine. Only alerts join it: a quota
 * past 75 %, the resume time, the other sessions that wait. The keys are behind `?`. */
export function Foot(props: { d: SessionDetail }) {
  const others = () => state.sessions.filter((x) => x.state === "waiting" && x.id !== props.d.head.id).length;
  const [line] = createResource(() => statusKey(props.d.head, props.d.turns.length), statusLine);
  return (
    <div class="foot">
      <span class={`mode ${props.d.head.permission}`}>
        {t(`session.footmode.${props.d.head.permission}` as never)}
      </span>
      <span class="mono">{props.d.head.model}</span>
      <span class={`ctx ${gaugeLevel(props.d.head.context_pct)}`}>ctx {props.d.head.context_pct} %</span>
      <For each={(props.d.quota ?? []).filter((q) => q.used_pct > QUOTA_SHOWN)}>
        {(q) => <Gauge label={q.window} pct={q.used_pct} mark={q.expected_pct} note={paceNote(q)} />}
      </For>
      <Show when={props.d.head.standing?.resumes_at}>
        {(at) => <span class="warn">{t("session.resumes", { at: hour(at()) })}</span>}
      </Show>
      <Show when={others() > 0}>
        <a class="waits" href={href("/")}>
          {t("session.waiting_others", { n: others() })}
        </a>
      </Show>
      <Show when={line.latest}>
        <span class="status-line">{line.latest}</span>
      </Show>
    </div>
  );
}

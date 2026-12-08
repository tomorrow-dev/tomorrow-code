import { Show } from "solid-js";
import { state } from "../../data";
import type { QuotaPace } from "../../gen/QuotaPace";
import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { http } from "../../net";
import { FIVE_HOUR, SEVEN_DAY } from "../../quota";
import { createResource } from "../../resource";
import { href } from "../../router";
import { QuotaBars, type QuotaLine } from "../shared/QuotaBars";
import { FOOTMODE, statusKey } from "./context";

/** Amber from 70 %, orange from 85 %, red from 95 %, as the footer of the TUI. */
export const gaugeLevel = (pct: number) => (pct >= 95 ? "bad" : pct >= 85 ? "hot" : pct >= 70 ? "warn" : "");

function hour(epoch: number) {
  return new Date(epoch * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

const lines = (quota: QuotaPace[]): QuotaLine[] =>
  quota.map((q) => ({
    label: q.window,
    used: q.used_pct,
    reset: q.reset,
    length: q.window === "5h" ? FIVE_HOUR : SEVEN_DAY,
  }));

/** `/usage`: each window of the subscription with its use, the steady-pace mark and the time to the reset. */
export function UsageCard(props: { quota: QuotaPace[] }) {
  return (
    <div class="usage-card">
      <Show when={props.quota.length > 0} fallback={<small>{t("session.usage.none")}</small>}>
        <QuotaBars lines={lines(props.quota)} />
      </Show>
    </div>
  );
}

/** The first line of the user's `statusLine` command for the session; empty without one. */
async function statusLine(key: string): Promise<string> {
  const id = key.split("|")[0] ?? "";
  const res = await http(`/api/statusline?id=${encodeURIComponent(id)}`, undefined, {
    background: true,
  });
  if (!res.ok) throw new Error(`statusline: ${res.status}`);
  return res.status === 200 ? await res.text() : "";
}

/** The foot of the input, on one line: the model and the user's statusLine. Only alerts join it: a mode other than
 * manual, the context and a quota from 70 % (a quota ahead of its pace too), the resume time, the other sessions that
 * wait. The keys are behind `?`. */
export function Foot(props: { d: SessionDetail }) {
  const others = () => state.sessions.filter((x) => x.state === "waiting" && x.id !== props.d.head.id).length;
  const [line, { refetch }] = createResource(() => statusKey(props.d.head, props.d.turns.length), statusLine);
  return (
    <div class="foot">
      <Show when={props.d.head.permission !== "ask"}>
        <span class={`mode ${props.d.head.permission}`}>{t(FOOTMODE[props.d.head.permission] as never)}</span>
      </Show>
      <span class="mono">{props.d.head.model}</span>
      <Show when={props.d.head.context_pct >= 70}>
        <span class={`ctx ${gaugeLevel(props.d.head.context_pct)}`}>ctx {props.d.head.context_pct} %</span>
      </Show>
      <QuotaBars lines={lines(props.d.quota ?? [])} alerts />
      <Show when={props.d.head.standing?.resumes_at}>
        {(at) => <span class="warn">{t("session.resumes", { at: hour(at()) })}</span>}
      </Show>
      <Show when={others() > 0}>
        <a class="waits" href={href("/")}>
          {t("session.waiting_others", { n: others() })}
        </a>
      </Show>
      <Show when={line.error}>
        <span class="warn" role="alert">
          {t("session.statusline_failed")}{" "}
          <button class="linkish" type="button" onClick={() => void refetch()}>
            {t("state.retry")}
          </button>
        </span>
      </Show>
      <Show when={line.latest}>
        <span class="status-line">{line.latest}</span>
      </Show>
    </div>
  );
}

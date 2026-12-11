import { Show } from "solid-js";
import { state } from "../../data";
import { euros } from "../../format";
import type { QuotaPace } from "../../gen/QuotaPace";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SessionHead } from "../../gen/SessionHead";
import { t } from "../../i18n";
import { http } from "../../net";
import { FIVE_HOUR, SEVEN_DAY } from "../../quota";
import { createResource } from "../../resource";
import { href } from "../../router";
import { QuotaBars, type QuotaLine, WorkLeft } from "../shared/QuotaBars";
import { statusKey } from "./context";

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

/** What is left of the tightest window, when it is 20 % or less: said in words, with the page of the usage. */
const quotaLeft = (quota: QuotaPace[]): number | null => {
  const used = Math.max(0, ...quota.map((q) => q.used_pct));
  return quota.length > 0 && used >= 80 ? Math.max(0, Math.round(100 - used)) : null;
};

/** The alerts of the input, in its bar: the context and a quota from 70 % (a quota ahead of its pace too), the
 * resume time, the other sessions that wait. The keys are behind `?`. */
export function Foot(props: { d: SessionDetail }) {
  const others = () => state.sessions.filter((x) => x.state === "waiting" && x.id !== props.d.head.id).length;
  return (
    <div class="foot">
      <Show when={props.d.head.context_pct >= 70}>
        <span class={`ctx ${gaugeLevel(props.d.head.context_pct)}`}>ctx {props.d.head.context_pct} %</span>
      </Show>
      <Show when={quotaLeft(props.d.quota ?? [])}>
        {(left) => (
          <a class={left() < 5 ? "warn bad" : "warn"} href={href("/capacity")}>
            {t("session.quota_left", { n: left() })}
          </a>
        )}
      </Show>
      <Show when={props.d.head.standing?.resumes_at}>
        {(at) => <span class="warn">{t("session.resumes", { at: hour(at()) })}</span>}
      </Show>
      <Show when={others() > 0}>
        <a class="waits" href={href("/")}>
          {t("session.waiting_others", { n: others() })}
        </a>
      </Show>
    </div>
  );
}

/** Whether the session runs on a subscription: the daemon gives its standing, or the pace of its windows. */
export const subscribed = (head: SessionHead, quota?: QuotaPace[] | null): boolean =>
  head.standing !== null || (quota ?? []).length > 0;

/** A cost as the session shows it, like the line under the input: in euros on an API account, « inclus » on a
 * subscription, nothing when it is zero. `cost` is dollars, or the « $1.23 » of the daemon. */
export function spent(cost: string | number, subscription: boolean): string | null {
  const usd = typeof cost === "number" ? cost : Number(/^\$(\d+(?:\.\d+)?)$/.exec(cost.trim())?.[1] ?? 0);
  if (!(usd > 0)) return null;
  if (subscription) return t("session.included");
  return euros(usd, state.settings.eur_per_100_usd) ?? `$${usd.toFixed(2)}`;
}

/** Under the input, one quiet line: on a subscription, what its windows leave in hours of work at the pace so far;
 * on an API account, what the session cost, in euros. Nothing when the data is missing. */
export function CostLine(props: { d: SessionDetail }) {
  const quota = () => props.d.quota ?? [];
  const subscription = () => subscribed(props.d.head, quota());
  return (
    <Show
      when={subscription()}
      fallback={
        <Show when={spent(props.d.head.cost, false)}>
          {(eur) => <p class="cost-line">{t("session.cost_eur", { eur: eur() })}</p>}
        </Show>
      }
    >
      <WorkLeft lines={lines(quota())} class="cost-line" />
    </Show>
  );
}

/** The first line of the user's `statusLine` command, among the details of the panel; nothing without one. */
export function StatusLine(props: { d: SessionDetail }) {
  const [line, { refetch }] = createResource(() => statusKey(props.d.head, props.d.turns.length), statusLine);
  return (
    <>
      <Show when={line.error}>
        <span>{t("session.kv.statusline")}</span>
        <span class="warn" role="alert">
          {t("session.statusline_failed")}{" "}
          <button class="linkish" type="button" onClick={() => void refetch()}>
            {t("state.retry")}
          </button>
        </span>
      </Show>
      <Show when={line.latest}>
        <span>{t("session.kv.statusline")}</span>
        <span title={line.latest}>{line.latest}</span>
      </Show>
    </>
  );
}

import { createSignal, For, onCleanup, Show } from "solid-js";
import { clock, DAY, duration, remaining, weekday } from "../../format";
import type { Usage } from "../../gen/Usage";
import { t } from "../../i18n";
import { FIVE_HOUR, quotaPace, quotaRemaining, SEVEN_DAY, workLeft } from "../../quota";
import "./quotaBars.css";

/** A window of a subscription: its use in percent, its reset (Unix seconds) and its length (ms). */
export type QuotaLine = { label: string; used: number; reset: number; length: number };

/** The 5 h and 7 d windows of a subscription account. */
export const subscriptionLines = (
  u: Extract<Usage, { kind: "subscription" }>,
  five: string,
  seven: string,
): QuotaLine[] => [
  { label: five, used: u.window_5h, reset: u.window_5h_resets_at, length: FIVE_HOUR },
  { label: seven, used: u.window_7d, reset: u.window_7d_resets_at, length: SEVEN_DAY },
];

/** A window joins an alert-only place (the foot, the Vue) from this share, or when its pace runs ahead. */
const ALERT = 70;

const paced = (q: QuotaLine, now: number) =>
  quotaPace({ utilization: q.used / 100, reset: q.reset * 1000, status: "allowed" }, q.length, now);

/** Whether a window needs to be seen: past 70 % or ahead of its pace. */
export const quotaAlert = (q: QuotaLine, now = Date.now()) => q.used >= ALERT || paced(q, now).level !== "ok";

function left(reset: number, now: number) {
  const r = quotaRemaining(reset * 1000, now);
  if (r.unit === "minutes") return t("quota.left_m", { minutes: r.minutes });
  if (r.unit === "hours")
    return t("quota.left_h", { hours: r.hours, minutes: String(r.minutes).padStart(2, "0") });
  return t("quota.left_d", { days: r.days, hours: r.hours });
}

/** One line per window: label, the bar with a mark where a steady pace would be, the use and the time to the reset.
 * Colour only when the window runs hot. `alerts` keeps the windows that need to be seen. */
export function QuotaBars(props: { lines: QuotaLine[]; alerts?: boolean }) {
  const [now, setNow] = createSignal(Date.now());
  const clock = setInterval(() => setNow(Date.now()), 30_000);
  onCleanup(() => clearInterval(clock));
  const shown = () =>
    props.lines
      .filter((q) => !props.alerts || quotaAlert(q, now()))
      .map((q) => ({ q, pace: paced(q, now()) }));
  return (
    <Show when={shown().length > 0}>
      <span class="qbars">
        <For each={shown()}>
          {(x) => (
            <span class={`qbar ${x.pace.level}`} title={`${t("quota.reset_in")} ${left(x.q.reset, now())}`}>
              <span class="ql">{x.q.label}</span>
              <span
                class="qtrack"
                role="progressbar"
                aria-label={x.q.label}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={Math.round(x.q.used)}
              >
                <i style={{ width: `${Math.min(100, x.q.used)}%` }} />
                <b aria-hidden="true" style={{ left: `${x.pace.elapsed * 100}%` }} />
              </span>
              <span class="qp num">{Math.round(x.q.used)} %</span>
              <span class="qleft num">{left(x.q.reset, now())}</span>
            </span>
          )}
        </For>
      </span>
    </Show>
  );
}

/** « At this pace: 1 h 40 of work on the 5-hour window · the week lasts until Thu 09:00 »: each window in hours of
 * work at the pace so far. Nothing for a window not used yet, nothing at all without one. */
export function WorkLeft(props: { lines: QuotaLine[]; class?: string }) {
  const [now, setNow] = createSignal(Date.now());
  const clock30 = setInterval(() => setNow(Date.now()), 30_000);
  onCleanup(() => clearInterval(clock30));
  const parts = () =>
    props.lines.flatMap((q) => {
      const w = workLeft(q.used / 100, q.reset * 1000, q.length, now());
      if (!w) return [];
      const week = q.length === SEVEN_DAY;
      const window = t(week ? "quota.window_week" : "quota.window_5h");
      if ("limit" in w) {
        const secs = Math.floor((w.limit - now()) / 1000);
        return [t("quota.work_for", { d: secs >= DAY ? remaining(secs, 0) : duration(secs), window })];
      }
      const at = Math.floor(w.reopens / 1000);
      return [t("quota.lasts_until", { window, at: week ? `${weekday(at)} ${clock(at)}` : clock(at) })];
    });
  return (
    <Show when={parts().length > 0}>
      <p class={props.class}>
        {t("quota.at_pace")} {parts().join(" · ")}
      </p>
    </Show>
  );
}

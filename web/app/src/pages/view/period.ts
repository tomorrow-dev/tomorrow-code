import { createMemo, createRoot, createSignal } from "solid-js";
import { state } from "../../data";
import { HOUR, nowSecs } from "../../format";
import type { PeriodId } from "../../gen/PeriodId";
import type { PeriodSummary } from "../../gen/PeriodSummary";
import { t } from "../../i18n";

const VISIT = "tmrw.lastVisit";
const ABSENCE = 12 * HOUR;

const lastVisit = Number(localStorage.getItem(VISIT) ?? 0);
const stamp = () => localStorage.setItem(VISIT, String(nowSecs()));
window.addEventListener("pagehide", stamp);
document.addEventListener("visibilitychange", () => document.hidden && stamp());

// The period is never remembered: every visit starts on "Today".
export const [period, setPeriod] = createSignal<PeriodId>("today");

/** Summaries the daemon computed; "since your visit" only exists after an absence. */
export const periods = createRoot(() =>
  createMemo(() =>
    state.periods.filter(
      (p) => p.id !== "since_visit" || (lastVisit > 0 ? nowSecs() - lastVisit > ABSENCE : true),
    ),
  ),
);

export const summary = createRoot(() =>
  createMemo<PeriodSummary | undefined>(() => periods().find((p) => p.id === period()) ?? periods()[0]),
);

export const fromTs = createRoot(() => createMemo(() => summary()?.from ?? 0));

/** Texts of a period: page title and segment label. */
export function labels(p: PeriodSummary) {
  return { title: t(`per.${p.id}.title` as const), seg: t(`per.${p.id}.seg` as const) };
}

import { createMemo, For, Show } from "solid-js";
import type { BacklogHealth } from "../../gen/BacklogHealth";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import { type Key, t } from "../../i18n";
import { Empty } from "../../ui/Empty";
import { plainText } from "../session/md";
import { Rich } from "../session/Rich";
import { dayLabel } from "./List";
import { dueOf, groupOf } from "./rows";

const WEEKS = 14;
const WEEK_MS = 7 * 86_400_000;
const HEALTH: Record<BacklogHealth, { label: Key; tone: string }> = {
  green: { label: "wm.green", tone: "ok" },
  amber: { label: "wm.amber", tone: "warn" },
  red: { label: "wm.red", tone: "bad" },
};
const BAR: Record<string, string> = {
  done: "done",
  doing: "run",
  turn: "run",
  review: "run",
  blocked: "block",
};

/** The Monday of the week before this one: the chart starts there, a week of past before today. */
const startOfChart = (now: number): number => {
  const d = new Date(now);
  d.setHours(12, 0, 0, 0);
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7) - 7);
  return d.getTime();
};
const at = (day: string) => Date.parse(`${day}T12:00:00`);

/** The dates at a glance: one row per milestone, the items that lead there, and today. A phone gets one card each. */
export default function Timeline(props: {
  milestones: BacklogMilestone[];
  items: BacklogItem[];
  open: (i: BacklogItem) => void;
  openMilestones: () => void;
  add: () => void;
}) {
  const now = Date.now();
  const from = startOfChart(now);
  /** A date as a share of the chart, held inside it. */
  const pos = (ms: number) => Math.min(1, Math.max(0, (ms - from) / (WEEKS * WEEK_MS)));
  const weeks = Array.from({ length: WEEKS }, (_, i) => from + i * WEEK_MS);
  const itemsOf = (m: BacklogMilestone) =>
    props.items.filter((i) => i.project === m.project && i.milestone === m.id && i.status !== "proposed");
  const rows = createMemo(() => props.milestones.map((m) => ({ m, items: itemsOf(m) })));
  const pct = (m: BacklogMilestone) => (m.total > 0 ? (m.done / m.total) * 100 : 0);
  const differs = (m: BacklogMilestone) => !!m.forecast && !!m.due && m.forecast !== m.due;

  /** Nothing dated: no milestone nor item has a date, the chart would be empty. */
  const dated = () => props.milestones.some((m) => m.due) || props.items.some((i) => dueOf(i));
  /** The health the pilot wrote, never « on track » while nothing is delivered. */
  const health = (m: BacklogMilestone) => (m.health === "green" && m.done === 0 ? null : m.health);
  const Pill = (p: { m: BacklogMilestone }) => (
    <Show when={health(p.m)}>
      {(h) => <span class={`wl-pill ${HEALTH[h()].tone}`}>{t(HEALTH[h()].label)}</span>}
    </Show>
  );

  return (
    <Show
      when={dated()}
      fallback={
        <Empty
          icon="calendar"
          text={props.milestones.length > 0 ? t("wk.tl_none") : t("we.tl_p")}
          action={{ label: t("we.ms_a"), run: props.add }}
        />
      }
    >
      <div class="tl-d" data-content style={{ "--t": pos(now) }}>
        <div class="tl-hd">
          <span />
          <div class="tl-weeks">
            <For each={weeks}>
              {(w, i) => <span>{i() % 2 === 0 ? dayLabel(new Date(w).toISOString().slice(0, 10)) : ""}</span>}
            </For>
          </div>
        </div>
        <div class="tl-body">
          <i class="tl-today" aria-hidden="true" />
          <For each={rows()}>
            {(r) => (
              <>
                <div class="tl-r ms">
                  <button class="tl-lab" type="button" onClick={props.openMilestones}>
                    <b>{r.m.title}</b>
                    <Pill m={r.m} />
                  </button>
                  <div class="tl-track">
                    <Show when={r.m.due}>
                      {(d) => (
                        <i
                          class="tl-dia"
                          style={{ left: `${pos(at(d())) * 100}%` }}
                          title={`${t("tl.date")} ${dayLabel(d())}`}
                        />
                      )}
                    </Show>
                    <Show when={differs(r.m)}>
                      <i
                        class="tl-dia fc"
                        style={{ left: `${pos(at(r.m.forecast as string)) * 100}%` }}
                        title={t("tl.forecast_on", { date: dayLabel(r.m.forecast as string) })}
                      />
                    </Show>
                  </div>
                </div>
                <For each={r.items}>
                  {(item) => {
                    const end = () => {
                      const d = dueOf(item, r.m);
                      return d ? at(d) : null;
                    };
                    return (
                      <div class="tl-r">
                        <button class="tl-lab sub" type="button" onClick={() => props.open(item)}>
                          <span>
                            <Rich text={item.title} />
                          </span>
                        </button>
                        <div class="tl-track">
                          <Show when={end()}>
                            {(e) => (
                              <button
                                class={`tl-bx ${BAR[groupOf(item)] ?? ""}`}
                                type="button"
                                aria-label={plainText(item.title)}
                                style={{
                                  left: `${pos(e() - WEEK_MS) * 100}%`,
                                  width: `${Math.max(2, (pos(e()) - pos(e() - WEEK_MS)) * 100)}%`,
                                }}
                                onClick={() => props.open(item)}
                              />
                            )}
                          </Show>
                        </div>
                      </div>
                    );
                  }}
                </For>
              </>
            )}
          </For>
        </div>
        <p class="tl-legend muted">
          <i class="tl-dia" /> {t("tl.date")} <i class="tl-dia fc" /> {t("tl.forecast")} <i class="tl-line" />{" "}
          {t("tl.today")}
        </p>
      </div>
      <div class="tl-m" data-content>
        <For each={rows()}>
          {(r) => (
            <article class="tl-card">
              <header>
                <button class="tl-lab" type="button" onClick={props.openMilestones}>
                  <b>{r.m.title}</b>
                </button>
                <Pill m={r.m} />
              </header>
              <span class="tl-bar" role="img" aria-label={`${Math.round(pct(r.m))} %`}>
                <i style={{ width: `${pct(r.m)}%` }} />
              </span>
              <p class="muted">
                {t("wm.delivered", { done: r.m.done, total: r.m.total })}
                <Show when={r.m.due}>
                  {(due) => (
                    <>
                      {" "}
                      · {t("tl.date")} <b>{dayLabel(due())}</b>
                    </>
                  )}
                </Show>
                <Show when={r.m.forecast}>
                  {" "}
                  · {t("tl.forecast")} <b>{dayLabel(r.m.forecast as string)}</b>
                </Show>
              </p>
              <Show when={r.items.length > 0}>
                <details>
                  <summary>{t("tl.items", { n: r.items.length })}</summary>
                  <ul>
                    <For each={r.items}>
                      {(item) => (
                        <li>
                          <button type="button" onClick={() => props.open(item)}>
                            <Rich text={item.title} />
                          </button>
                        </li>
                      )}
                    </For>
                  </ul>
                </details>
              </Show>
            </article>
          )}
        </For>
      </div>
    </Show>
  );
}

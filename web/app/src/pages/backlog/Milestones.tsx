import { createMemo, createResource, createSignal, For, Show } from "solid-js";
import { duration } from "../../format";
import type { BacklogHealth } from "../../gen/BacklogHealth";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { BacklogProgress } from "../../gen/BacklogProgress";
import { type Key, t } from "../../i18n";
import { Icon } from "../../shell/Icon";
import { curve, loadMetrics } from "./Flow";
import { dayLabel, kTokens } from "./List";

const HEALTH: Record<BacklogHealth, { label: Key; tone: string }> = {
  green: { label: "wm.green", tone: "ok" },
  amber: { label: "wm.amber", tone: "warn" },
  red: { label: "wm.red", tone: "bad" },
};

const pct = (m: BacklogMilestone) =>
  m.progress?.value ?? (m.total > 0 ? Math.round((m.done / m.total) * 100) : 0);

/** The ring of a milestone: the share delivered, its colour doubled by the word beside it. */
/** The health the pilot wrote, never « on track » while nothing is delivered. */
const health = (m: BacklogMilestone) => (m.health === "green" && m.done === 0 ? null : m.health);

function Ring(props: { m: BacklogMilestone }) {
  const tone = () => {
    const h = health(props.m);
    return h ? HEALTH[h].tone : "";
  };
  return (
    <span
      class={`wl-ring ${tone()}`}
      style={{ "--v": pct(props.m) }}
      role="img"
      aria-label={`${pct(props.m)} %`}
    >
      <b>{pct(props.m)}%</b>
    </span>
  );
}

/** Will the date hold? One card per milestone with its verdict, then the curve and three figures of the one chosen. */
export default function Milestones(props: {
  milestones: BacklogMilestone[];
  items: BacklogItem[];
  project: string;
  progress?: BacklogProgress;
  subtitle: string;
  add: () => void;
  back: () => void;
  open: (i: BacklogItem) => void;
}) {
  const [chosen, setChosen] = createSignal<string | null>(null);
  const current = createMemo(
    () => props.milestones.find((m) => `${m.project}/${m.id}` === chosen()) ?? props.milestones[0],
  );
  const [metrics, { refetch }] = createResource(
    () => {
      const m = current();
      return m ? { p: m.project, f: `milestone:${m.id}` } : null;
    },
    (k) => loadMetrics(k.p, k.f),
  );
  const risky = () => props.milestones.filter((m) => m.health === "amber" || m.health === "red").length;
  const sub = () =>
    [
      props.subtitle,
      props.progress ? t("wm.project_pct", { v: props.progress.value }) : "",
      risky() > 0
        ? t("wm.sub", { n: props.milestones.length, m: risky() })
        : t("wm.sub_ok", { n: props.milestones.length }),
    ]
      .filter(Boolean)
      .join(" · ");

  return (
    <section class="wm" aria-label={t("wm.title")}>
      <header class="wl-head wm-head">
        <div>
          <button class="wl-link wt-back" type="button" onClick={props.back}>
            <Icon name="left" /> {t("wm.back")}
          </button>
          <h1>{t("wm.title")}</h1>
          <p class="muted">{sub()}</p>
        </div>
        <button class="btn sm" type="button" onClick={props.add}>
          <Icon name="plus" /> {t("wm.add")}
        </button>
      </header>
      <Show
        when={props.milestones.length > 0}
        fallback={
          <div class="wl-empty" data-content>
            <span class="wl-art" aria-hidden="true">
              <Icon name="calendar" />
            </span>
            <b>{t("we.ms_t")}</b>
            <p class="muted">{t("we.ms_p")}</p>
            <button class="btn sm primary" type="button" onClick={props.add}>
              {t("we.ms_a")}
            </button>
          </div>
        }
      >
        <div class="wm-grid" role="group" aria-label={t("wm.title")}>
          <For each={props.milestones}>
            {(m) => (
              <button
                class="wm-card"
                classList={{ on: current() === m }}
                type="button"
                aria-pressed={current() === m}
                onClick={() => setChosen(`${m.project}/${m.id}`)}
              >
                <span class="wm-top">
                  <Ring m={m} />
                  <span class="wm-name">
                    <b>{m.title}</b>
                    <small class="muted">{t("wm.delivered", { done: m.done, total: m.total })}</small>
                  </span>
                </span>
                <span class="wm-pills">
                  <span class={`wl-pill ${health(m) ? HEALTH[health(m) as BacklogHealth].tone : ""}`}>
                    {health(m) ? t(HEALTH[health(m) as BacklogHealth].label) : t("wm.none")}
                  </span>
                  <span class="muted wm-dates">
                    <Show when={m.due}>
                      {(due) => (
                        <>
                          {t("wm.your")} <b>{dayLabel(due())}</b>
                        </>
                      )}
                    </Show>
                    <Show when={m.forecast}>
                      {(end) => (
                        <>
                          {m.due ? " · " : ""}
                          {t("wm.expected")} <b>{dayLabel(end())}</b>
                        </>
                      )}
                    </Show>
                  </span>
                </span>
                <Show when={m.health_note}>
                  <span class="wm-note">{m.health_note?.replace(/\s*\n\s*/g, " ")}</span>
                </Show>
              </button>
            )}
          </For>
        </div>
        <Show when={current()}>
          {(m) => (
            <div class="wm-two" data-content>
              <div class="wm-chart">
                <h2>{t("wm.progress", { title: m().title })}</h2>
                <Show
                  when={metrics.state !== "pending"}
                  fallback={<span class="skel" style={{ height: "120px" }} />}
                >
                  <Show
                    when={metrics()}
                    fallback={
                      <div class="card empty-big err-card" role="alert">
                        <b>{t("wm.err_t")}</b>
                        <p>{t("wm.err_p")}</p>
                        <button class="btn sm primary" type="button" onClick={() => void refetch()}>
                          {t("wl.retry")}
                        </button>
                      </div>
                    }
                  >
                    {(d) => {
                      const top = () => Math.max(1, ...d().burnup.map((b) => b.total));
                      return (
                        <svg
                          class="wm-svg"
                          viewBox="0 0 300 90"
                          preserveAspectRatio="none"
                          role="img"
                          aria-label={t("wm.progress", { title: m().title })}
                        >
                          <polyline
                            class="flow-total"
                            points={curve(
                              d().burnup.map((b) => b.total),
                              top(),
                            )}
                          />
                          <polyline
                            class="flow-done"
                            points={curve(
                              d().burnup.map((b) => b.done),
                              top(),
                            )}
                          />
                        </svg>
                      );
                    }}
                  </Show>
                </Show>
              </div>
              <div class="wm-figs">
                <h2>{t("wm.numbers")}</h2>
                <Show when={metrics()}>
                  {(d) => (
                    <div class="wm-fig">
                      <div>
                        <b>{d().per_week.toFixed(1)}</b>
                        <span>{t("wm.speed")}</span>
                      </div>
                      <div>
                        <b>{d().cycle_median_secs !== null ? duration(d().cycle_median_secs ?? 0) : "—"}</b>
                        <span>{t("wm.per_item")}</span>
                      </div>
                      <div>
                        <b>{d().forecast ? dayLabel(d().forecast as string) : "—"}</b>
                        <span>{t("wm.fig_expected")}</span>
                      </div>
                    </div>
                  )}
                </Show>
                <h2>{t("wm.review")}</h2>
                {(() => {
                  const mine = () =>
                    props.items.filter((i) => i.project === m().project && i.milestone === m().id);
                  const done = () => mine().filter((i) => i.status === "done");
                  const spent = () =>
                    mine().reduce(
                      (n, i) => n + i.sheet.skills_used.reduce((k, u) => k + (u.tokens ?? 0), 0),
                      0,
                    );
                  const span = () => {
                    const at = done().flatMap((i) => (i.done_at === null ? [] : [i.done_at]));
                    return at.length < 2 ? 0 : Math.max(...at) - Math.min(...at);
                  };
                  return (
                    <div class="wm-fig">
                      <div>
                        <b>{done().length}</b>
                        <span>{t("wm.r_done")}</span>
                      </div>
                      <div>
                        <b>{done().filter((i) => i.proof !== null).length}</b>
                        <span>{t("wm.r_proven")}</span>
                      </div>
                      <div>
                        <b>{mine().filter((i) => i.status === "test" || i.status === "blocked").length}</b>
                        <span>{t("wm.r_you")}</span>
                      </div>
                      <div>
                        <b>{kTokens(spent())}</b>
                        <span>{t("wm.r_cost")}</span>
                      </div>
                      <div>
                        <b>{duration(span())}</b>
                        <span>{t("wm.r_time")}</span>
                      </div>
                    </div>
                  );
                })()}
                <p class="muted">{t("wm.foot")}</p>
              </div>
            </div>
          )}
        </Show>
      </Show>
    </section>
  );
}

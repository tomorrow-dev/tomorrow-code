import { createMemo, createSignal, For, Show } from "solid-js";
import { plainDate, projectName } from "../../format";
import type { BacklogHorizon } from "../../gen/BacklogHorizon";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import { type Key, t } from "../../i18n";
import { createResource } from "../../resource";
import { project } from "../../router";
import { inScope } from "../../shell/scope";
import { Progress } from "../../ui/Progress";
import { Skeleton } from "../../ui/Skeleton";
import { EmptyBig } from "../shared/EmptyBig";
import { loadBacklog } from "./backlog";
import "./backlog.css";

const LANES: { horizon: BacklogHorizon; label: Key }[] = [
  { horizon: "now", label: "rm.now" },
  { horizon: "next", label: "rm.next" },
  { horizon: "later", label: "rm.later" },
];

function Milestone(props: { m: BacklogMilestone }) {
  const m = () => props.m;
  const pct = () => (m().total ? (m().done / m().total) * 100 : 0);
  return (
    <article class="card card-pad rm-ms">
      <b class="rm-title">{m().title}</b>
      <Show when={!project()}>
        <small class="muted">{projectName(m().project)}</small>
      </Show>
      <Progress
        pct={pct()}
        status={m().total > 0 && m().done === m().total ? "done" : "run"}
        label={t("rm.progress", { title: m().title })}
      />
      <div class="rm-meta muted">
        <span>{t("rm.items", { done: m().done, total: m().total })}</span>
        <span>
          {m().due
            ? t("rm.due", { date: plainDate(Date.parse(`${m().due}T12:00:00`) / 1000) })
            : t("rm.no_due")}
        </span>
        <Show when={m().appetite_days !== null}>
          <span>{t("rm.appetite", { n: m().appetite_days as number })}</span>
        </Show>
      </div>
    </article>
  );
}

export default function Roadmap() {
  const [data, { refetch }] = createResource(() => ({ p: project() }), loadBacklog, { initialValue: null });
  const [only, setOnly] = createSignal("");
  const all = createMemo(() => {
    const d = data();
    return d && d !== "error" ? d.milestones.filter((m) => inScope(m.project)) : [];
  });
  const projects = () => [...new Set(all().map((m) => m.project))];
  const shown = () => all().filter((m) => !only() || m.project === only());

  return (
    <main class="page pg-backlog">
      <header class="page-head">
        <div>
          <h1>{t("nav.roadmap")}</h1>
        </div>
      </header>
      <Show
        when={data() !== null}
        fallback={
          <div class="rm-lanes" aria-busy="true">
            <For each={LANES}>
              {() => (
                <section class="rm-lane">
                  <Skeleton width="40%" />
                  <Skeleton height="96px" />
                </section>
              )}
            </For>
          </div>
        }
      >
        <Show
          when={data() !== "error"}
          fallback={
            <div class="card empty-big" role="alert">
              <b>{t("kb.error")}</b>
              <div class="ob-acts">
                <button class="btn sm primary" type="button" onClick={() => void refetch()}>
                  {t("state.retry")}
                </button>
              </div>
            </div>
          }
        >
          <Show
            when={all().length > 0}
            fallback={<EmptyBig title={t("rm.none")} text={t("rm.none_hint")} actions={[]} />}
          >
            <Show when={projects().length > 1}>
              <div class="chips rm-filter" role="group" aria-label={t("rm.project")}>
                <button class="chip" type="button" aria-pressed={only() === ""} onClick={() => setOnly("")}>
                  {t("rm.all")}
                </button>
                <For each={projects()}>
                  {(p) => (
                    <button class="chip" type="button" aria-pressed={only() === p} onClick={() => setOnly(p)}>
                      {projectName(p)}
                    </button>
                  )}
                </For>
              </div>
            </Show>
            <div class="rm-lanes">
              <For each={LANES}>
                {(lane) => (
                  <section class="rm-lane" aria-label={t(lane.label)}>
                    <div class="kb-head">
                      <b>{t(lane.label)}</b>
                      <span class="muted">{shown().filter((m) => m.horizon === lane.horizon).length}</span>
                    </div>
                    <For
                      each={shown().filter((m) => m.horizon === lane.horizon)}
                      fallback={<div class="kb-empty muted">{t("rm.none_lane")}</div>}
                    >
                      {(m) => <Milestone m={m} />}
                    </For>
                  </section>
                )}
              </For>
            </div>
          </Show>
        </Show>
      </Show>
    </main>
  );
}

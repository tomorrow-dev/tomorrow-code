import { createMemo, createSignal, For, Show } from "solid-js";
import { refusal, state } from "../../data";
import { plainDate, projectName } from "../../format";
import type { BacklogHorizon } from "../../gen/BacklogHorizon";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import { type Key, t } from "../../i18n";
import { createResource } from "../../resource";
import { navigate, project } from "../../router";
import { inScope } from "../../shell/scope";
import { toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
import { Progress } from "../../ui/Progress";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import { EmptyBig } from "../shared/EmptyBig";
import { backlogStamp, loadBacklog } from "./backlog";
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

/** First opening of a project: its roadmap proposed from the repository, the goal being the only question. */
function Propose(props: { target: string; done: () => void }) {
  const [goal, setGoal] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const run = async () => {
    setBusy(true);
    const why = await refusal({ cmd: "propose_roadmap", project: props.target, goal: goal().trim() || null });
    setBusy(false);
    if (why === null) {
      toast(t("rm.proposed"));
      navigate("/kanban");
      props.done();
    }
  };
  return (
    <form
      class="card card-pad rm-propose"
      onSubmit={(e) => {
        e.preventDefault();
        void run();
      }}
    >
      <p class="muted">{t("rm.propose_hint")}</p>
      <label>
        <span class="muted">{t("rm.goal")}</span>
        <input type="text" value={goal()} onInput={(e) => setGoal(e.currentTarget.value)} />
      </label>
      <button class="btn sm primary" type="submit" disabled={busy()}>
        {t("rm.propose")}
      </button>
    </form>
  );
}

export default function Roadmap() {
  const [data, { refetch }] = createResource(() => ({ p: project(), v: backlogStamp() }), loadBacklog, {
    initialValue: null,
  });
  const [only, setOnly] = createSignal("");
  const all = createMemo(() => {
    const d = data();
    return d && d !== "error" ? d.milestones.filter((m) => inScope(m.project)) : [];
  });
  const projects = () => [...new Set(all().map((m) => m.project))];
  const target = () => project() || (state.projects.length === 1 ? (state.projects[0]?.id ?? "") : "");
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
            <SkeletonWord />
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
          fallback={<ErrorCard what={t("kb.what")} retry={() => void refetch()} />}
        >
          <Show
            when={all().length > 0}
            fallback={
              <>
                <EmptyBig title={t("rm.none")} text={t("rm.none_hint")} actions={[]} />
                <Show when={target()}>{(p) => <Propose target={p()} done={() => void refetch()} />}</Show>
              </>
            }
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

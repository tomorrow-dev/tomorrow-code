import { For, type JSX, lazy, Show } from "solid-js";
import { state } from "../../data";
import { decisionTitle, queue, short } from "../../decisions";
import { AgentCount, AgentLine } from "../../doing/Agent";
import { workingOn } from "../../doing/rules";
import { plainDate, projectName } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { Decision } from "../../gen/Decision";
import { say, t } from "../../i18n";
import { createResource } from "../../resource";
import { href, navigate, project } from "../../router";
import { inScope } from "../../shell/scope";
import { Badge } from "../../ui/Badge";
import { ErrorCard } from "../../ui/ErrorCard";
import { Progress } from "../../ui/Progress";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import { backlogStamp, loadBacklog } from "../backlog/backlog";
import { Rich } from "../session/Rich";
import { EmptyBig } from "../shared/EmptyBig";
import Evening from "./Evening";
import { onScreen, setOpenDecision, setReviewing, setReviewScope } from "./openDecision";
import { UpToYou } from "./UpToYou";

const FirstWin = lazy(() => import("./FirstWin"));
const LINE = 120;
const DOING_MAX = 3;
const SHIPPED_MAX = 4;
const startOfToday = (): number => new Date().setHours(0, 0, 0, 0) / 1000;
const dueSecs = (due: string): number => new Date(`${due}T00:00:00`).getTime() / 1000;
const proven = (i: BacklogItem): number => i.criteria.filter((c) => c.proof !== null).length;

const dot = (id: string | null): JSX.Element => {
  const p = state.projects.find((x) => x.id === id);
  return <span class={`pdot p${p?.color ?? 0}`} />;
};

/** The project of a line under its title; the same reading everywhere on the page. */
function Who(props: { project: string | null; title: string }) {
  return (
    <span class="tx">
      <b title={props.title}>
        <Rich text={props.title} />
      </b>
      <small>
        {dot(props.project)}
        <span>{props.project ? projectName(props.project) : ""}</span>
      </small>
    </span>
  );
}

function Skeletons() {
  return (
    <div class="hm" aria-busy="true">
      <SkeletonWord />
      <Skeleton height="220px" />
      <Skeleton width="60%" height="24px" />
      <For each={[0, 1, 2]}>{() => <Skeleton height="48px" />}</For>
    </div>
  );
}

/** The home of the Vue: where the work stands today, and what waits for the person. */
export default function Home() {
  const [data, { refetch }] = createResource(() => ({ p: project(), v: backlogStamp() }), loadBacklog, {
    initialValue: null,
  });
  const from = startOfToday();
  const loaded = () => {
    const d = data();
    return d && d !== "error" ? d : null;
  };
  const items = () => loaded()?.items.filter((i) => inScope(i.project)) ?? [];
  const milestones = () => loaded()?.milestones.filter((m) => inScope(m.project)) ?? [];
  const milestoneOf = (i: BacklogItem) =>
    milestones().find((m) => m.id === i.milestone && m.project === i.project);
  const mine = () => items().filter((i) => i.assignee === "you" && i.status !== "done");
  const doing = () => items().filter((i) => i.status === "doing");
  const shipped = () =>
    items()
      .filter((i) => i.status === "done" && i.updated_at >= from)
      .sort((a, b) => b.updated_at - a.updated_at);
  const active = (): BacklogMilestone[] => milestones().filter((m) => m.horizon === "now");
  /** The questions, one line for each project, the most urgent first (the queue is already in that order). */
  const lines = () => {
    const by = new Map<string, Decision[]>();
    for (const d of queue()) by.set(d.project ?? "", [...(by.get(d.project ?? "") ?? []), d]);
    // The same text said several times for a project is one line with a counter.
    return [...by.entries()].map(([key, list]) => {
      const titles = new Map<string, number>();
      for (const d of list) titles.set(decisionTitle(d), (titles.get(decisionTitle(d)) ?? 0) + 1);
      return {
        key,
        list,
        distinct: titles.size,
        repeat: titles.get(list[0] ? decisionTitle(list[0]) : "") ?? 1,
      };
    });
  };
  /** The projects in scope that have no question: said as « All clear », never left out. */
  const clear = () =>
    state.projects.filter((p) => inScope(p.id) && !queue().some((d) => d.project === p.id)).slice(0, 5);
  const answer = (key: string, list: Decision[]) => {
    if (list.some(onScreen)) {
      setReviewScope(key);
      setReviewing(true);
    } else if (list[0]) setOpenDecision(list[0].id);
  };
  const waiting = () => mine().length + queue().length;
  const none = () => items().length === 0 && queue().length === 0 && milestones().length === 0;

  const step = (i: BacklogItem) =>
    i.criteria.length > 0
      ? t("home.step_proven", { done: proven(i), total: i.criteria.length })
      : t("home.step_working");
  const pct = (i: BacklogItem) => (i.criteria.length > 0 ? (proven(i) / i.criteria.length) * 100 : 0);
  const remaining = (i: BacklogItem) => {
    const due = milestoneOf(i)?.due;
    return due ? t("home.until", { date: plainDate(dueSecs(due)) }) : "";
  };

  return (
    <Show when={data() !== "error"} fallback={<ErrorCard what={t("kb.what")} retry={() => void refetch()} />}>
      <Show when={loaded()} fallback={<Skeletons />}>
        <Show
          when={!none()}
          fallback={
            <EmptyBig
              title={t("home.empty")}
              text={t("home.empty_hint")}
              actions={[{ label: t("home.to_backlog"), run: () => navigate("/travail") }]}
            />
          }
        >
          <div class="hm">
            <AgentCount sessions={state.sessions.filter((s) => inScope(s.project))} />
            <UpToYou />
            <FirstWin items={items()} />
            <Show when={waiting() === 0}>
              <p class="hm-calm">{t("home.calm")}</p>
            </Show>
            <Show when={lines().length > 0 || clear().length > 0 || mine().length > 0}>
              <section class="hm-sec" aria-label={t("home.projects")}>
                <h2>
                  {t("home.projects")}
                  <small>{t("home.in_total", { n: queue().length })}</small>
                </h2>
                <div class="hm-box">
                  <For each={lines()}>
                    {({ key, list, distinct, repeat }) => (
                      <div class="hm-row hm-q" data-id={list[0]?.id} onClick={() => answer(key, list)}>
                        <span class="tx">
                          <b>{key ? projectName(key) : t("drawer.all_projects")}</b>
                          <small title={list[0] ? decisionTitle(list[0]) : ""}>
                            {t("home.urgent", {
                              text: list[0] ? short(decisionTitle(list[0]), LINE) : "",
                            })}
                            {repeat > 1 ? ` ×${repeat}` : ""}
                          </small>
                        </span>
                        <small class="hm-eta">{t("home.questions", { n: distinct })}</small>
                        <button class="btn sm" type="button" data-act>
                          {t("home.answer")}
                        </button>
                      </div>
                    )}
                  </For>
                  <For each={clear()}>
                    {(p) => (
                      <div class="hm-row hm-ok">
                        <span class="tx">
                          <b>{projectName(p.id)}</b>
                          <small>{t("home.nothing_line")}</small>
                        </span>
                        <small class="hm-eta">{t("home.clear")}</small>
                      </div>
                    )}
                  </For>
                </div>
                <Show when={lines().length > 1 && queue().filter(onScreen).length > 1}>
                  <button
                    class="btn sm"
                    type="button"
                    onClick={() => {
                      setReviewScope(null);
                      setReviewing(true);
                    }}
                  >
                    {t("decide.review")}
                  </button>
                </Show>
                <For each={mine()}>
                  {(i) => (
                    <div class="hm-row">
                      <Who project={i.project} title={i.title} />
                      <Badge status={i.status === "blocked" ? "block" : "test"} />
                      <a class="btn sm" href={href(`/travail?item=${i.id}`)}>
                        {t("home.open")}
                      </a>
                    </div>
                  )}
                </For>
              </section>
            </Show>

            <div class="hm-glance" role="group" aria-label={t("home.today")}>
              <div classList={{ "hm-you": waiting() > 0 }}>
                <b>{waiting()}</b>
                <small>{t("uy.title")}</small>
              </div>
              <div>
                <b>{doing().length}</b>
                <small>{t("home.doing_title")}</small>
              </div>
              <div>
                <b>{shipped().length}</b>
                <small>{t("home.shipped")}</small>
              </div>
            </div>
            <p class="hm-sum">{t("home.sum", { doing: doing().length, done: shipped().length })}</p>

            <section class="hm-sec" aria-label={t("home.doing_title")}>
              <h2>
                {t("home.doing_title")}
                <small>{doing().length}</small>
              </h2>
              <For
                each={doing().slice(0, DOING_MAX)}
                fallback={<p class="hm-none">{t("home.doing_none")}</p>}
              >
                {(i) => (
                  <div class="agent-group">
                    <div class="hm-row">
                      <Who project={i.project} title={i.title} />
                      <span class="hm-step">
                        <small>{step(i)}</small>
                        <Progress pct={pct(i)} status="run" label={`${i.title} ${step(i)}`} />
                      </span>
                      <small class="hm-eta">{remaining(i)}</small>
                    </div>
                    <For each={workingOn(state.sessions, i.project, i.id)}>{(s) => <AgentLine s={s} />}</For>
                  </div>
                )}
              </For>
              <Show when={doing().length > DOING_MAX}>
                <p class="hm-none">{t("home.more_n", { n: doing().length - DOING_MAX })}</p>
              </Show>
            </section>

            <section class="hm-sec" aria-label={t("home.shipped")}>
              <h2>{t("home.shipped")}</h2>
              <For
                each={shipped().slice(0, SHIPPED_MAX)}
                fallback={<p class="hm-none">{t("home.shipped_none")}</p>}
              >
                {(i) => (
                  <div class="hm-row">
                    <Who project={i.project} title={i.title} />
                    <small class="hm-eta">{plainDate(i.updated_at)}</small>
                  </div>
                )}
              </For>
              <Show when={shipped().length > SHIPPED_MAX}>
                <p class="hm-none">{t("home.more_n", { n: shipped().length - SHIPPED_MAX })}</p>
              </Show>
            </section>

            <Show when={active().length > 0}>
              <section class="hm-sec" aria-label={t("home.milestones")}>
                <h2>{t("home.milestones")}</h2>
                <For each={active()}>
                  {(m) => (
                    <div class="hm-row">
                      <Who project={m.project} title={m.title} />
                      <span class="hm-step">
                        <small>{t("rm.items", { done: m.done, total: m.total })}</small>
                        <Progress
                          pct={m.total > 0 ? (m.done / m.total) * 100 : 0}
                          status={m.total > 0 && m.done === m.total ? "done" : "run"}
                          label={t("rm.progress", { title: m.title })}
                        />
                      </span>
                      <small class="hm-eta">
                        {m.due ? t("rm.due", { date: plainDate(dueSecs(m.due)) }) : t("rm.no_due")}
                      </small>
                    </div>
                  )}
                </For>
              </section>
            </Show>
            <Evening />
            <Show when={project() || state.projects.length === 1}>
              <a class="hm-none" href={href("/mise-en-place", project() || state.projects[0]?.id)}>
                {t("home.setup")}
              </a>
            </Show>
          </div>
        </Show>
      </Show>
    </Show>
  );
}

import { For, Show } from "solid-js";
import { asksYou, state } from "../../data";
import { decisionTitle, dueIn, queue, resolve, SIMPLE_KINDS, short } from "../../decisions";
import { useNow, what } from "../../doing/Agent";
import { live, sessionTitle } from "../../doing/rules";
import { fullDate, plainDate, projectName, when } from "../../format";
import type { Decision } from "../../gen/Decision";
import type { Session } from "../../gen/Session";
import type { SessionState } from "../../gen/SessionState";
import { say, t } from "../../i18n";
import { href, navigate } from "../../router";
import { inScope, underWay } from "../../shell/scope";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Row } from "../../ui/Row";
import { UpdateLine } from "../shared/WhatsNew";
import { Composer } from "./Composer";
import { onScreen, setOpenDecision, setReviewing, setReviewScope } from "./openDecision";
import type { Week } from "./View";

const YOU_MAX = 5;
const RECENT_MAX = 5;
const RUNNING_MAX = 5;
const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};
const last = (s: Session) => s.ended_at ?? s.doing?.at ?? s.started_at;

function Project(props: { id: string | null }) {
  const color = () => state.projects.find((p) => p.id === props.id)?.color ?? 0;
  return (
    <>
      <span class={`pdot p${color()}`} />
      {props.id ? projectName(props.id) : t("drawer.all_projects")}
    </>
  );
}

function Head(props: { title: string; n?: number; right?: string; to?: string }) {
  return (
    <div class="hm-h">
      <h2>
        {props.title}
        <Show when={props.n}>
          <span>{` · ${props.n}`}</span>
        </Show>
      </h2>
      <Show when={props.to} fallback={<span>{props.right}</span>}>
        {(to) => <a href={to()}>{props.right}</a>}
      </Show>
    </div>
  );
}

/** The home: the input first, then what waits for you, what runs and the last sessions, one line each. */
/** The actions of a decision's menu (ADR 0024): its answer first, then its detail and the session that asked. */
const decisionActs = defineActions("decision", (d: Decision, answer: () => void): Act[] => {
  const out: Act[] = [
    { id: "answer", label: short(say(d.action), 32), run: answer },
    { id: "open", label: t("home.a.open"), run: () => setOpenDecision(d.id) },
  ];
  const s = d.session;
  if (s) {
    const page = `/session?s=${s}`;
    out.push({ id: "session", label: t("home.a.session"), run: () => navigate(page), href: href(page) });
  }
  return out;
});

export default function Home(props: { week: Week | null }) {
  const now = useNow();
  const mine = () => queue().filter((d) => asksYou(d) && inScope(d.project));
  const working = () => state.sessions.filter((s) => underWay(s) && inScope(s.project));
  const recent = () =>
    state.sessions
      .filter((s) => !underWay(s) && inScope(s.project))
      .sort((a, b) => last(b) - last(a))
      .slice(0, RECENT_MAX);
  const title = (s: Session) =>
    sessionTitle(s, [], t("doing.untitled", { date: plainDate(s.started_at || Date.now() / 1000) }));
  const answer = (d: Decision) => {
    if (SIMPLE_KINDS.has(d.kind) && onScreen(d)) resolve([d]);
    else setOpenDecision(d.id);
  };
  const actionsOf = (d: Decision) => decisionActs(d, () => answer(d));
  const menu = useActionMenu<Decision>();
  const milestone = () =>
    props.week?.milestones
      .filter((m) => m.total > 0 && m.done < m.total)
      .sort((a, b) => (a.due ?? "9999").localeCompare(b.due ?? "9999"))[0];

  return (
    <>
      <Composer variant="home" />
      <UpdateLine />
      <Show when={mine().length > 0}>
        <section class="hm-sec hm-you" aria-label={t("home.you")}>
          <Head title={t("home.you")} n={mine().length} />
          <div class="hm-box">
            <For each={mine().slice(0, YOU_MAX)}>
              {(d) => (
                <Row
                  title={
                    <>
                      {decisionTitle(d)}
                      <Show when={dueIn(d) === null}>
                        <span class="hm-what" title={fullDate(d.created_at)}>
                          {` · ${when(d.created_at, now())}`}
                        </span>
                      </Show>
                    </>
                  }
                  status={<span class="st att" />}
                  project={<Project id={d.project} />}
                  meta={
                    <button class="btn sm" type="button" data-act data-id={d.id} onClick={() => answer(d)}>
                      {short(say(d.action), 14)}
                    </button>
                  }
                  onOpen={() => setOpenDecision(d.id)}
                  menu={menu.on(d)}
                  onMore={(el) => menu.openAt(d, el)}
                >
                  <Show when={dueIn(d)}>
                    {(n) => (
                      <span class="hm-due" title={t("home.due", { n: n() })}>
                        {t("home.due_short", { n: n() })}
                      </span>
                    )}
                  </Show>
                </Row>
              )}
            </For>
          </div>
          <Show when={menu.menu()}>
            {(m) => <ActionMenu at={m()} acts={actionsOf(m().of)} close={menu.close} />}
          </Show>
          <Show when={mine().length > YOU_MAX}>
            <button
              class="hm-more"
              type="button"
              onClick={() => {
                if (mine().some(onScreen)) {
                  setReviewScope(null);
                  setReviewing(true);
                } else setOpenDecision(mine()[YOU_MAX]?.id ?? null);
              }}
            >
              {mine().length - YOU_MAX === 1
                ? t("home.you_more_one")
                : t("home.you_more", { n: mine().length - YOU_MAX })}
            </button>
          </Show>
        </section>
      </Show>
      <Show when={working().length > 0}>
        <section class="hm-sec" aria-label={t("home.running")}>
          <Head
            title={t("home.running")}
            n={working().length}
            right={working().length > RUNNING_MAX ? t("home.see_all") : ""}
            to={working().length > RUNNING_MAX ? href("/sessions?filter=running") : undefined}
          />
          <div class="hm-box">
            <For each={working().slice(0, RUNNING_MAX)}>
              {(s) => (
                <Row
                  title={
                    <>
                      {title(s)}
                      <span class="hm-what">{` · ${[what(s, now()), s.model].filter(Boolean).join(" · ")}`}</span>
                    </>
                  }
                  status={<span class="st run" />}
                  project={<Project id={s.project} />}
                  meta={live(now() - s.started_at)}
                  href={href(`/session?s=${s.id}`)}
                />
              )}
            </For>
          </div>
        </section>
      </Show>
      <Show when={recent().length > 0}>
        <section class="hm-sec" aria-label={t("home.recent")}>
          <Head title={t("home.recent")} right={t("home.see_all")} to={href("/sessions")} />
          <div class="hm-box">
            <For each={recent()}>
              {(s) => (
                <Row
                  title={title(s)}
                  status={<span class={`st ${ST[s.state]}`} />}
                  project={<Project id={s.project} />}
                  meta={
                    <span title={fullDate(last(s))}>
                      {`${t(`home.res_${s.state}` as const)} · ${when(last(s), now())}`}
                    </span>
                  }
                  href={href(`/session?s=${s.id}`)}
                />
              )}
            </For>
          </div>
        </section>
      </Show>
      <Show when={props.week}>
        {(w) => (
          <p class="hm-week">
            {w().done === 1 ? t("home.week_one") : t("home.week", { n: w().done })}
            <Show when={milestone()}>
              {(m) => (
                <>
                  {" · "}
                  {t("home.week_ms", { title: m().title, pct: Math.round((m().done / m().total) * 100) })}
                </>
              )}
            </Show>
            {" · "}
            <a href={href("/journal?view=bilan&period=week")}>{t("home.to_week")}</a>
          </p>
        )}
      </Show>
    </>
  );
}

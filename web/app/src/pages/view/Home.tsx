import { createMemo, For, Show } from "solid-js";
import { asksYou, state } from "../../data";
import { decisionTitle, dueIn, queue, resolve, SIMPLE_KINDS, short } from "../../decisions";
import { useNow } from "../../doing/Agent";
import { itemOfTicket, live, phaseOf, sessionTitle, stepTitle } from "../../doing/rules";
import { fullDate, plainDate, projectName, when } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Decision } from "../../gen/Decision";
import type { Session } from "../../gen/Session";
import type { SessionState } from "../../gen/SessionState";
import { say, t } from "../../i18n";
import { createResource } from "../../resource";
import { href, navigate } from "../../router";
import { inScope, scopedProject, toReview, underWay } from "../../shell/scope";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Row } from "../../ui/Row";
import { backlogStamp, loadColumn } from "../backlog/backlog";
import { plainText } from "../session/md";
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
const itemKey = (project: string | null | undefined, id: string) => `${project ?? ""}#${id}`;
/** The name the pilot gives a session of a step, « Titre de l'élément… · 1/3 : style(da): … »: its item, then its step. */
const STEP_NAME = /^(?:(.+?) · )?\d+\/\d+ : (.*)$/s;

/** The items under way and in test, of the projects in scope: what the home says of the work, not of its sessions. */
async function loadActive(scope: { p: string }): Promise<BacklogItem[]> {
  const pages = await Promise.all([loadColumn(scope.p, "doing"), loadColumn(scope.p, "test")]);
  return pages.flatMap((page) => (page && page !== "error" ? page.items : []));
}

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
  const [active] = createResource(() => ({ p: scopedProject(), v: backlogStamp() }), loadActive, {
    initialValue: [],
  });
  const items = createMemo(() => (active() ?? []).filter((i) => inScope(i.project)));
  const mine = () => queue().filter((d) => asksYou(d) && inScope(d.project));
  const waiting = () => mine().length + toReview().length;
  const itemOf = (s: Session) => {
    const id = itemOfTicket(s.ticket);
    return id ? items().find((i) => i.id === id && i.project === s.project) : undefined;
  };
  const working = () => state.sessions.filter((s) => underWay(s) && inScope(s.project));
  /** One line per item at work, its sessions behind it; a session of no item keeps its own line. */
  const running = createMemo(() => {
    const seen = new Set<string>();
    const out: { item?: BacklogItem; s: Session }[] = [];
    for (const s of working()) {
      const item = itemOf(s);
      if (item) {
        if (seen.has(itemKey(item.project, item.id))) continue;
        seen.add(itemKey(item.project, item.id));
      }
      out.push({ item, s });
    }
    return out;
  });
  /** What a line is about: its item, else its title; the same work said twice is one line. */
  const keyOf = (s: Session) => {
    const id = itemOfTicket(s.ticket);
    return id ? itemKey(s.project, id) : `${s.project}\u0000${title(s)}`;
  };
  /** The ended sessions, one line per item or per title, none of the work still under way above. */
  const recent = () => {
    const seen = new Set(working().map(keyOf));
    return state.sessions
      .filter((s) => !underWay(s) && inScope(s.project))
      .sort((a, b) => last(b) - last(a))
      .filter((s) => {
        const key = keyOf(s);
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      })
      .slice(0, RECENT_MAX);
  };
  const title = (s: Session) => {
    const item = itemOf(s);
    if (item) return plainText(item.title);
    const own = sessionTitle(
      s,
      [],
      t("doing.untitled", { date: plainDate(s.started_at || Date.now() / 1000) }),
    );
    const step = STEP_NAME.exec(own);
    return step ? step[1] || stepTitle(step[2] ?? "") || own : own;
  };
  /** The step at work of an item: its number, its title and when it first ran. */
  const stepOf = (item: BacklogItem) => {
    const at = item.steps.findIndex((x) => x.state === "running" || x.state === "waiting_decision");
    const step = item.steps[at];
    return step
      ? { n: at + 1, of: item.steps.length, title: stepTitle(step.title), since: step.started_at }
      : null;
  };
  /** Since when the work runs: its step's first run, not the last restart of its session. */
  const since = (line: { item?: BacklogItem; s: Session }) => {
    const step = line.item ? stepOf(line.item) : null;
    return Math.min(line.s.started_at, step?.since ?? line.s.started_at);
  };
  /** What the work does now, in a sentence: « il écrit le code · jetons de design, étape 1 sur 3 ». */
  const doing = (line: { item?: BacklogItem; s: Session }) => {
    const he = t(`doing.he.${phaseOf({ ...line.s, started_at: since(line) }, now())}` as const);
    const step = line.item ? stepOf(line.item) : null;
    if (!step) return he;
    return step.title
      ? t("home.step", { what: he, step: step.title, n: step.n, of: step.of })
      : t("home.step_n", { what: he, n: step.n, of: step.of });
  };
  const answer = (d: Decision) => {
    if (SIMPLE_KINDS.has(d.kind) && onScreen(d)) resolve([d]);
    else setOpenDecision(d.id);
  };
  const review = (i: BacklogItem) =>
    navigate(`/work?item=${encodeURIComponent(i.id)}`, { project: i.project });
  /** « Décider »: the questions of the inbox one after the other, else the first work to validate. */
  const decide = () => {
    const first = mine()[0];
    if (first && mine().some(onScreen)) {
      setReviewScope(null);
      setReviewing(true);
    } else if (first) setOpenDecision(first.id);
    else {
      const item = toReview()[0];
      if (item) review(item);
    }
  };
  const actionsOf = (d: Decision) => decisionActs(d, () => answer(d));
  const menu = useActionMenu<Decision>();

  return (
    <>
      <Composer variant="home" />
      <UpdateLine />
      <Show when={waiting() > 0}>
        <section class="hm-sec hm-you" aria-label={t("home.you")}>
          <div class="hm-h">
            <h2>{waiting() === 1 ? t("home.decide_one") : t("home.decide", { n: waiting() })}</h2>
            <button class="btn sm primary" type="button" onClick={decide}>
              {t("home.decide_go")}
            </button>
          </div>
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
            <For each={toReview().slice(0, Math.max(0, YOU_MAX - mine().length))}>
              {(i) => (
                <Row
                  title={
                    <>
                      {plainText(i.title)}
                      <span class="hm-what">{` · ${t("home.review_what")}`}</span>
                    </>
                  }
                  status={<span class="st att" />}
                  project={<Project id={i.project} />}
                  meta={
                    <button class="btn sm" type="button" onClick={() => review(i)}>
                      {t("home.review")}
                    </button>
                  }
                  onOpen={() => review(i)}
                />
              )}
            </For>
          </div>
          <Show when={menu.menu()}>
            {(m) => <ActionMenu at={m()} acts={actionsOf(m().of)} close={menu.close} />}
          </Show>
          <Show when={waiting() > YOU_MAX}>
            <button class="hm-more" type="button" onClick={decide}>
              {waiting() - YOU_MAX === 1
                ? t("home.you_more_one")
                : t("home.you_more", { n: waiting() - YOU_MAX })}
            </button>
          </Show>
        </section>
      </Show>
      <Show when={running().length > 0}>
        <section class="hm-sec" aria-label={t("home.running")}>
          <Head
            title={t("home.running")}
            n={running().length}
            right={running().length > RUNNING_MAX ? t("home.see_all") : ""}
            to={running().length > RUNNING_MAX ? href("/sessions?filter=running") : undefined}
          />
          <div class="hm-box">
            <For each={running().slice(0, RUNNING_MAX)}>
              {(line) => (
                <Row
                  title={
                    <>
                      {line.item ? plainText(line.item.title) : title(line.s)}
                      <span class="hm-what">{` · ${doing(line)}`}</span>
                    </>
                  }
                  status={<span class="st run" />}
                  project={<Project id={line.s.project} />}
                  meta={live(now() - since(line))}
                  href={
                    line.item
                      ? href(`/work?item=${encodeURIComponent(line.item.id)}`, line.item.project)
                      : href(`/session?s=${line.s.id}`)
                  }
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
                    <span title={`${t(`home.res_${s.state}` as const)} · ${fullDate(last(s))}`}>
                      {when(last(s), now())}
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
            {" · "}
            <a href={href("/journal?view=bilan&period=week")}>{t("home.to_week")}</a>
          </p>
        )}
      </Show>
    </>
  );
}

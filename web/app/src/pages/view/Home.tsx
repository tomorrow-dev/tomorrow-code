import { createMemo, For, Show } from "solid-js";
import { asksYou, state } from "../../data";
import { decisionTitle, dueIn, queue, resolve, SIMPLE_KINDS, sayOf, short } from "../../decisions";
import { useNow } from "../../doing/Agent";
import { itemOfTicket, live, phaseOf, sessionTitle, stepCount, stepName, stepTitle } from "../../doing/rules";
import { fullDate, plainDate, projectName, when } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Decision } from "../../gen/Decision";
import type { Session } from "../../gen/Session";
import type { SessionState } from "../../gen/SessionState";
import { say, t } from "../../i18n";
import { createResource } from "../../resource";
import { href, navigate } from "../../router";
import { inScope, scopedProject, toReview, underWay, waitingForYou } from "../../shell/scope";
import { type Act, ActionMenu, MoreButton, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Row } from "../../ui/Row";
import { backlogStamp, loadColumn } from "../backlog/backlog";
import { anyMergeOf } from "../backlog/MergeAsk";
import { plainText } from "../session/md";
import { UpdateLine } from "../shared/WhatsNew";
import { Composer } from "./Composer";
import { questionsOf, shownOption } from "./choices";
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

/** The question a decision asks, whole: the first one of a framing, never its subject alone nor a cut sentence. */
const askedOf = (d: Decision): string => {
  const q = questionsOf(d)[0];
  return q?.text.trim() ? plainText(sayOf(d, q.text)) : decisionTitle(d);
};
/** The answers a card offers in one click, its suggestion first: those of its one question, when few and short. */
const CHOICES_MAX = 3;
const CHOICE_CHARS = 32;
const choicesOf = (d: Decision): string[] => {
  const options = d.detail.kind === "question" ? d.detail.question.options : [];
  return options.length <= CHOICES_MAX && options.every((o) => shownOption(say(o)).length <= CHOICE_CHARS)
    ? options
    : [];
};
/** A question whose answers do not fit on its card, or that waits for words: « Répondre » opens it. */
const asksWords = (d: Decision): boolean => d.detail.kind === "scoping" || d.detail.kind === "question";
/** A merge the card answers as the item's sheet does: « Fusionner », or « Ne pas fusionner… » that asks why. A base
 * with changes of its own asks more: the card opens it. */
const plainMerge = (d: Decision): boolean =>
  d.kind === "delivery" && (anyMergeOf(d)?.base_dirty.length ?? 0) === 0;
/** Merges it: the answer the merge names, else the suggestion of an older delivery. */
const merge = (d: Decision) => resolve([d], anyMergeOf(d) ? "merge" : null);

/** The home: the input first, then what waits for you, what runs and the last sessions, one line each. */
/** The actions of a decision's menu (ADR 0024): its answer first, then its detail and the session that asked. */
const decisionActs = defineActions("decision", (d: Decision, answer: () => void): Act[] => {
  const out: Act[] = plainMerge(d)
    ? [
        { id: "merge", label: t("merge.merge"), run: () => merge(d) },
        { id: "refuse", label: t("merge.refuse_open"), run: () => setOpenDecision(d.id) },
        { id: "open", label: t("home.a.open"), run: () => setOpenDecision(d.id) },
      ]
    : [
        ...choicesOf(d).map((o, i) => ({
          id: `choice-${i}`,
          label: short(shownOption(say(o)), 32),
          run: () => resolve([d], o),
        })),
        ...(choicesOf(d).length === 0 && !asksWords(d)
          ? [{ id: "answer", label: short(say(d.action), 32), run: answer }]
          : []),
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
  const waiting = () => waitingForYou().length;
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
  /** The ended sessions, one line per item or per title, none of the work still under way above nor any that has not
   * started yet. */
  const recent = () => {
    const seen = new Set(working().map(keyOf));
    return state.sessions
      .filter((s) => !underWay(s) && s.state !== "queued" && inScope(s.project))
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
    const step = stepName(own);
    return step ? step.item || step.step || own : own;
  };
  /** The step of an item the session runs, else its first at work: its title and when it first ran. */
  const stepOf = (item: BacklogItem, s: Session) => {
    const at = s.step
      ? s.step.index - 1
      : item.steps.findIndex((x) => x.state === "running" || x.state === "waiting_decision");
    const step = item.steps[at];
    return step ? { title: stepTitle(step.title), since: step.started_at } : null;
  };
  /** Since when the work runs: its step's first run, not the last restart of its session. */
  const since = (line: { item?: BacklogItem; s: Session }) => {
    const step = line.item ? stepOf(line.item, line.s) : null;
    return Math.min(line.s.started_at, step?.since ?? line.s.started_at);
  };
  /** What the work does now, in a sentence, with the counter of steps of the item: « il écrit le code · jetons de
   * design · 1/3 étapes ». */
  const doing = (line: { item?: BacklogItem; s: Session }) => {
    const he = t(`doing.he.${phaseOf({ ...line.s, started_at: since(line) }, now())}` as const);
    const step = line.item ? stepOf(line.item, line.s) : null;
    const count = line.item ? stepCount(line.item) : null;
    if (!step || !count) return he;
    return step.title
      ? t("home.step", { what: he, step: step.title, n: count.done, of: count.of })
      : t("home.step_n", { what: he, n: count.done, of: count.of });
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
  /** « 1 autre t'attend » opens that one; several walk through the questions. */
  const more = () => {
    if (waiting() - YOU_MAX > 1) return decide();
    const d = mine()[YOU_MAX];
    if (d) return setOpenDecision(d.id);
    const item = toReview()[YOU_MAX - mine().length];
    if (item) review(item);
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
                <div class="ui-row hm-ask" {...menu.on(d)}>
                  <span class="st att" />
                  <div class="hm-ask-main">
                    <button type="button" class="ui-row-title hm-ask-q" onClick={() => setOpenDecision(d.id)}>
                      {askedOf(d)}
                      <Show when={questionsOf(d).length > 1}>
                        <span class="hm-what">
                          {` · ${t("home.more_questions", { n: questionsOf(d).length - 1 })}`}
                        </span>
                      </Show>
                    </button>
                    <div class="hm-ask-acts">
                      <Show when={plainMerge(d)}>
                        <button
                          class="btn sm primary"
                          type="button"
                          data-act
                          data-id={d.id}
                          onClick={() => merge(d)}
                        >
                          {t("merge.merge")}
                        </button>
                        <button class="btn sm" type="button" onClick={() => setOpenDecision(d.id)}>
                          {t("merge.refuse_open")}
                        </button>
                      </Show>
                      <Show when={!plainMerge(d)}>
                        <Show
                          when={choicesOf(d).length > 0}
                          fallback={
                            <Show
                              when={asksWords(d)}
                              fallback={
                                <button
                                  class="btn sm primary"
                                  type="button"
                                  data-act
                                  data-id={d.id}
                                  onClick={() => answer(d)}
                                >
                                  {short(say(d.action), 24)}
                                </button>
                              }
                            >
                              <button
                                class="btn sm primary"
                                type="button"
                                onClick={() => setOpenDecision(d.id)}
                              >
                                {t("home.answer")}
                              </button>
                            </Show>
                          }
                        >
                          <For each={choicesOf(d)}>
                            {(o, i) => (
                              <button
                                class="btn sm"
                                classList={{ primary: i() === 0 }}
                                type="button"
                                data-act={i() === 0 ? "" : undefined}
                                data-id={i() === 0 ? d.id : undefined}
                                title={i() === 0 ? t("home.suggested") : undefined}
                                onClick={() => resolve([d], o)}
                              >
                                {shownOption(say(o))}
                              </button>
                            )}
                          </For>
                        </Show>
                      </Show>
                      <Show when={dueIn(d)}>
                        {(n) => (
                          <span class="hm-due" title={t("home.due", { n: n() })}>
                            {t("home.due_short", { n: n() })}
                          </span>
                        )}
                      </Show>
                    </div>
                  </div>
                  <span class="ui-row-acts">
                    <MoreButton onOpen={(el) => menu.openAt(d, el)} />
                  </span>
                  <span class="ui-row-proj">
                    <Project id={d.project} />
                  </span>
                  <span class="ui-row-meta" title={fullDate(d.created_at)}>
                    {when(d.created_at, now())}
                  </span>
                </div>
              )}
            </For>
            <For each={toReview().slice(0, Math.max(0, YOU_MAX - mine().length))}>
              {(i) => (
                <Row
                  title={
                    <>
                      {plainText(i.title)}
                      <span class="hm-what">
                        {` · ${t(i.status === "blocked" ? "home.blocked_what" : "home.review_what")}`}
                      </span>
                    </>
                  }
                  status={<span class="st att" />}
                  project={<Project id={i.project} />}
                  meta={
                    <button class="btn sm" type="button" onClick={() => review(i)}>
                      {t(i.status === "blocked" ? "home.blocked_open" : "home.review")}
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
            <button class="hm-more" type="button" onClick={more}>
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
      <p class="hm-week">
        <Show when={props.week}>
          {(w) => (
            <>
              {w().done === 1 ? t("home.week_one") : t("home.week", { n: w().done })}
              {" · "}
            </>
          )}
        </Show>
        <a href={href("/journal?view=bilan&period=week")}>{t("home.to_week")}</a>
        {" · "}
        <a href={href("/capacity")}>{t("home.to_capacity")}</a>
      </p>
    </>
  );
}

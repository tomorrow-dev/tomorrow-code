import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { asksYou, loadState } from "../../data";
import {
  type Answered,
  decisionTitle,
  holdWhileRead,
  isLeaving,
  queue,
  resolve,
  sayOf,
  settleAnswers,
  short,
  snooze,
} from "../../decisions";
import type { Decision } from "../../gen/Decision";
import { say, t } from "../../i18n";
import { Code } from "../../rich";
import { navigate } from "../../router";
import { Icon } from "../../shell/Icon";
import { type Waiting, waitingForYou } from "../../shell/scope";
import { ErrorCard } from "../../ui/ErrorCard";
import { Progress } from "../../ui/Progress";
import { Skeleton } from "../../ui/Skeleton";
import { anyMergeOf, MergeAsk } from "../backlog/MergeAsk";
import { answer, Choices } from "./Answers";
import { questionsOf, shownOption } from "./choices";
import {
  onScreen,
  openDecision,
  reviewing,
  setOpenDecision,
  setReviewing,
  setReviewScope,
} from "./openDecision";

/** What a person staged for one question of the walk: the recommended answer (`choice` null), another one, or later. */
type Staged = { choice: string | null; note: string | null; later: boolean };

/** The name of a project folder, not its path. */
function projectName(path: string | null | undefined): string | null {
  if (!path) return null;
  return path.replace(/\/+$/, "").split("/").pop() || path;
}
const SEND_BACK = "send_back";
const SHOWN = 3;

/** Whether the walk settles `w` on its screen; the rest is only opened on its own page. */
const settledHere = (w: Waiting): w is Extract<Waiting, { kind: "decision" }> =>
  w.kind === "decision" && onScreen(w.d);

/** The other answers a decision offers: the options of a question after the recommended one. */
function others(d: Decision): string[] {
  return d.detail.kind === "question" ? d.detail.question.options.slice(1) : [];
}

/** Whether a decision is a framing: every question shows all its answers, the recommended one selected. */
const framing = (d: Decision): boolean => d.detail.kind === "scoping";

/** The answer button says what it does, as the item's sheet does (« Fusionner »): the suggestion when short, else OK;
 * a framing walks its questions with « OK ». */
function okLabel(d: Decision): string {
  const what = shownOption(say(d.recommended ?? d.action));
  return framing(d) || what.length > 24 ? t("decide.ok") : what;
}

/** Why the suggestion, when the daemon says more than the project's name: an empty « Pourquoi » is not shown. */
function whyOf(d: Decision): string {
  const why = sayOf(d, d.why ?? d.context).trim();
  const project = projectName(d.project);
  return why === project || why === d.project ? "" : why;
}

/** The technical side, folded under "Details": what the page already knows of the decision. */
function Details(props: { d: Decision }) {
  const d = () => props.d.detail;
  return (
    <>
      <Show when={props.d.why}>
        <p class="ds-ctx">{sayOf(props.d, props.d.context)}</p>
      </Show>
      <Show
        when={d().kind === "permission" ? (d() as Extract<Decision["detail"], { kind: "permission" }>) : null}
      >
        {(x) => (
          <>
            <pre class="code">$ {x().command}</pre>
            <p class="ds-ctx">{x().note}</p>
          </>
        )}
      </Show>
      <Show
        when={d().kind === "delivery" ? (d() as Extract<Decision["detail"], { kind: "delivery" }>) : null}
      >
        {(x) => (
          <ul class="proofs">
            <For each={x().proofs}>
              {(p) => (
                <li>
                  <span class="ok">✓</span>
                  {p.label}
                </li>
              )}
            </For>
          </ul>
        )}
      </Show>
      <Show when={d().kind === "trust" ? (d() as Extract<Decision["detail"], { kind: "trust" }>) : null}>
        {(x) => <p class="ds-ctx">{x().note}</p>}
      </Show>
    </>
  );
}

/**
 * The project questionnaire, one question at a time and made for the thumb: the question in plain words, the
 * suggestion already chosen and why, then "OK / Other choice / Later" at the bottom. "Other choice" opens the other
 * answers and a free field; the summary lists what will happen and nothing is applied before "Apply". Full screen
 * under 640 px, a sheet beyond. A single decision uses the same screen without the progress and the summary.
 */
export default function DecisionScreen() {
  const [mode, setMode] = createSignal<"ask" | "other">("ask");
  const [pick, setPick] = createSignal<string | null>(null);
  const [own, setOwn] = createSignal("");
  const [changing, setChanging] = createSignal(false);
  const [applied, setApplied] = createSignal<{ n: number; later: number } | null>(null);
  const [openAccepted, setOpenAccepted] = createSignal(false);
  let ok: HTMLButtonElement | undefined;

  const waiting = createMemo(() =>
    queue().filter((d) => d.id === openDecision() && asksYou(d) && !isLeaving(d.id)),
  );
  // The walk: everything the home counts as it stood when it began, the answers staged until "Apply".
  const [entries] = createSignal<Waiting[]>(
    reviewing() ? waitingForYou().filter((w) => w.kind !== "decision" || !isLeaving(w.d.id)) : [],
  );
  const items = () => entries().flatMap((w) => (settledHere(w) ? [w.d] : []));
  const [opened, setOpened] = createSignal<Waiting[]>([]);
  const [index, setIndex] = createSignal(0);
  // The question shown inside a framing, which asks several one screen at a time.
  const [qi, setQi] = createSignal(0);
  const [staged, setStaged] = createSignal<Record<string, Staged>>({});
  const total = () => (reviewing() ? entries().length : 0);
  const entry = () => (reviewing() ? entries()[index()] : undefined);
  const summary = () => reviewing() && index() >= total() && applied() === null;
  const current = () => {
    const w = entry();
    return reviewing() ? (w && settledHere(w) ? w.d : undefined) : waiting()[0];
  };
  /** The entry on screen that is settled on its page: only « Open » and « Skip » are offered. */
  const pageOnly = () => {
    const w = entry();
    return w && !settledHere(w) ? w : undefined;
  };
  // What is on screen waits: the question shown, and in a walk those already answered, staged until « Apply ».
  holdWhileRead(() =>
    reviewing()
      ? items().filter((d) => d === current() || staged()[d.id] !== undefined)
      : waiting().slice(0, 1),
  );
  const acceptable = () =>
    (reviewing()
      ? entries()
          .slice(index())
          .flatMap((w) => (settledHere(w) ? [w.d] : []))
      : waiting()
    ).filter((d) => !d.outside_envelope);
  const close = () => {
    setReviewing(false);
    setReviewScope(null);
    setOpenDecision(null);
  };
  const reset = () => {
    setMode("ask");
    setQi(0);
    setPick(null);
    setOwn("");
    queueMicrotask(() => ok?.focus());
  };
  createEffect(() => {
    if (applied() !== null) return;
    if (reviewing() ? total() === 0 : !current()) close();
  });
  const stage = (d: Decision, answer: Staged) => {
    setStaged((s) => ({ ...s, [d.id]: answer }));
    setIndex(changing() ? total() : index() + 1);
    setChanging(false);
    reset();
  };

  const accept = (d: Decision) => {
    if (reviewing()) return stage(d, { choice: null, note: null, later: false });
    if (framing(d)) answer(d);
    else resolve([d]);
    close();
  };
  // "OK" walks the questions of a framing, then answers the decision.
  const next = (d: Decision) => {
    if (framing(d) && qi() < questionsOf(d).length - 1) return setQi(qi() + 1);
    accept(d);
  };
  const later = (d: Decision) => {
    if (reviewing()) return stage(d, { choice: null, note: null, later: true });
    snooze([d]);
    close();
  };
  const choose = (d: Decision, option: string, text: string | null = null) => {
    if (reviewing()) return stage(d, { choice: option, note: text, later: false });
    resolve([d], option, text);
    close();
  };
  /** "OK, use this one": the typed answer wins over the listed one; the suggestion when nothing else is picked. */
  const useThis = (d: Decision) => {
    const typed = own().trim();
    if (typed) return d.kind === "delivery" ? choose(d, SEND_BACK, typed) : choose(d, typed);
    const option = pick();
    return option ? choose(d, option) : accept(d);
  };
  const acceptAll = () => {
    const list = acceptable();
    if (list.length === 0) return;
    if (!reviewing()) {
      resolve(list);
      return close();
    }
    setStaged((s) => ({
      ...s,
      ...Object.fromEntries(list.map((d) => [d.id, { choice: null, note: null, later: false }])),
    }));
    setIndex(total());
    reset();
  };
  const back = () => {
    if (qi() > 0 && !summary()) return setQi(qi() - 1);
    if (mode() === "other") {
      if (changing()) setIndex(total());
      setChanging(false);
      return reset();
    }
    setIndex(Math.max(0, index() - 1));
    reset();
  };
  const change = (d: Decision) => {
    setIndex(entries().findIndex((w) => w.kind === "decision" && w.d === d));
    setChanging(true);
    setMode("other");
    setPick(null);
    setOwn("");
  };
  const answerOf = (d: Decision): string => {
    const a = staged()[d.id];
    return a?.later ? t("queue.later") : shownOption(say(a?.note ?? a?.choice ?? d.recommended ?? d.action));
  };
  const kindOf = (d: Decision): "later" | "own" | "accepted" => {
    const a = staged()[d.id];
    return a?.later ? "later" : a && (a.choice !== null || a.note !== null) ? "own" : "accepted";
  };
  const group = (k: "later" | "own" | "accepted") => {
    const list = items().filter((d) => staged()[d.id] && kindOf(d) === k);
    return list.length > 0 ? [list] : [];
  };
  const answered = () => items().filter((d) => staged()[d.id]);
  const apply = () => {
    const list: Answered[] = answered().map((d) => ({
      d,
      later: staged()[d.id]?.later ?? false,
      choice: staged()[d.id]?.choice ?? null,
      note: staged()[d.id]?.note ?? null,
    }));
    settleAnswers(list.filter((a) => a.later || !framing(a.d)));
    for (const a of list) if (!a.later && framing(a.d)) answer(a.d);
    const first = opened()[0];
    if (first) return openNow(first);
    setApplied({ n: list.filter((a) => !a.later).length, later: list.filter((a) => a.later).length });
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      if (mode() === "other") return back();
      close();
      return;
    }
    const d = current();
    const typing =
      e.target instanceof HTMLElement && e.target.closest("input, textarea, [contenteditable]") !== null;
    if (!d || summary() || applied() !== null || typing || e.ctrlKey || e.metaKey || e.altKey) return;
    const interactive = e.target instanceof HTMLElement && e.target.closest("button, a, summary") !== null;
    const asking = mode() === "ask";
    // A merge is answered on its own buttons: no key merges it by surprise.
    const merge = anyMergeOf(d) !== null;
    if (e.key === "Enter" && !interactive && asking && !merge) {
      e.preventDefault();
      next(d);
    } else if (
      asking &&
      !merge &&
      e.key.toLowerCase() === "o" &&
      !framing(d) &&
      (others(d).length > 0 || d.kind === "delivery")
    ) {
      e.preventDefault();
      setMode("other");
    } else if (asking && !merge && !framing(d) && /^[1-9]$/.test(e.key)) {
      // `1` takes the recommendation, `2`… the other answers in the order shown.
      const n = Number(e.key) - 1;
      if (n === 0) {
        e.preventDefault();
        accept(d);
      } else if (others(d)[n - 1] !== undefined) {
        e.preventDefault();
        choose(d, others(d)[n - 1] as string);
      }
    } else if (reviewing() && asking && e.key.toLowerCase() === "j" && index() < total() - 1) {
      e.preventDefault();
      setIndex(index() + 1);
      reset();
    } else if (reviewing() && asking && e.key.toLowerCase() === "k" && (index() > 0 || qi() > 0)) {
      e.preventDefault();
      back();
    } else if (asking && e.key.toLowerCase() === "l") {
      e.preventDefault();
      later(d);
    } else if (asking && e.key === "A" && reviewing() && acceptable().length > 1) {
      e.preventDefault();
      acceptAll();
    } else if (e.key === "ArrowLeft" && (reviewing() || qi() > 0) && (index() > 0 || qi() > 0 || !asking)) {
      e.preventDefault();
      back();
    }
  };
  onMount(() => {
    document.addEventListener("keydown", onKey);
    queueMicrotask(() => ok?.focus());
  });
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const position = () => Math.min(index() + 1, total());
  const minutes = () =>
    Math.max(
      1,
      Math.round(
        entries()
          .slice(index())
          .reduce((s, w) => s + (w.kind === "decision" ? w.d.estimate_secs : 0), 0) / 60,
      ),
    );
  const canBack = () => applied() === null && (mode() === "other" || (reviewing() && index() > 0));
  const projectLine = () => {
    const w = entry();
    const p = w ? projectOf(w) : current()?.project;
    return p ? p.split("/").pop() : t("drawer.all_projects");
  };
  const projectOf = (w: Waiting) =>
    w.kind === "decision" ? w.d.project : w.kind === "item" ? w.i.project : w.s.project;
  const titleOf = (w: Waiting) =>
    w.kind === "decision" ? decisionTitle(w.d) : w.kind === "item" ? w.i.title : w.s.name;
  /** « Open »: the entry is settled on its own page once the walk is applied; the walk goes on. */
  const openLater = (w: Waiting) => {
    setOpened([...opened(), w]);
    setIndex(index() + 1);
    reset();
  };
  const skip = () => {
    setIndex(index() + 1);
    reset();
  };
  const openNow = (w: Waiting) => {
    close();
    if (w.kind === "decision") setOpenDecision(w.d.id);
    else if (w.kind === "item")
      navigate(`/work?item=${encodeURIComponent(w.i.id)}`, { project: w.i.project });
    else navigate("/work?v=board", { project: w.s.project });
  };
  const ready = () => loadState() === "ready";
  /** The title of the screen: the question of a framing on screen, whole, which its answers then do not repeat. */
  const asked = (d: Decision) => {
    const q = framing(d) && mode() === "ask" ? questionsOf(d)[qi()] : undefined;
    return q?.text.trim() ? sayOf(d, q.text) : decisionTitle(d);
  };

  return (
    <div class="ds-scrim" onClick={(e) => e.target === e.currentTarget && close()}>
      <section class="ds" role="dialog" aria-modal="true" aria-label={t("drawer.aria")}>
        <header class="ds-h">
          <Show
            when={canBack()}
            fallback={
              <button class="btn ghost icon sm" type="button" title={t("drawer.close")} onClick={close}>
                <Icon name="x" />
              </button>
            }
          >
            <button class="btn ghost icon sm" type="button" title={t("decide.back")} onClick={back}>
              <Icon name="left" />
            </button>
          </Show>
          <b class="ds-proj">{projectLine()}</b>
          <span class="sp" />
          <Show when={reviewing() && !summary() && applied() === null && acceptable().length > 1}>
            <button
              class="btn sm"
              type="button"
              title={acceptable()
                .map((d) => `${decisionTitle(d)} → ${shownOption(say(d.recommended ?? d.action))}`)
                .join("\n")}
              onClick={acceptAll}
            >
              {t("decide.accept_all", { n: acceptable().length })}
            </button>
          </Show>
        </header>
        <Show when={reviewing() && total() > 1 && !summary() && applied() === null && ready()}>
          <div class="ds-prog">
            <span class="num">{t("decide.of", { i: position(), n: total() })}</span>
            <Progress
              pct={(Math.min(index(), total()) / total()) * 100}
              status="run"
              label={t("decide.of", { i: position(), n: total() })}
            />
            <small>{t("decide.left", { n: total() - position(), m: minutes() })}</small>
          </div>
        </Show>
        <Show when={loadState() === "loading" && applied() === null}>
          <div class="ds-b" aria-busy="true">
            <Skeleton height="28px" />
            <Skeleton height="96px" />
          </div>
          <footer class="ds-f">
            <Skeleton height="48px" />
            <Skeleton height="48px" />
            <Skeleton height="48px" />
          </footer>
        </Show>
        <Show when={loadState() === "error" && applied() === null}>
          <div class="ds-b" role="alert">
            <h2 class="ds-q">{t("decide.err_t")}</h2>
            <p class="ds-ctx">{t("decide.err_d", { n: Object.keys(staged()).length })}</p>
          </div>
          <footer class="ds-f ds-f2">
            <button class="btn primary" type="button" onClick={() => location.reload()}>
              {t("state.retry")}
            </button>
            <button class="btn ghost" type="button" onClick={close}>
              {t("decide.home")}
            </button>
          </footer>
        </Show>
        <Show when={applied()}>
          {(a) => (
            <>
              <div class="ds-b">
                <h2 class="ds-q">{t("decide.done", { n: a().n + a().later })}</h2>
                <Show when={a().later > 0}>
                  <p class="ds-ctx">{t("decide.done_later", { n: a().later })}</p>
                </Show>
                <p class="ds-ctx">{t("decide.undo_note")}</p>
              </div>
              <footer class="ds-f ds-f2">
                <button
                  class="btn primary"
                  type="button"
                  ref={ok}
                  onClick={() => {
                    close();
                    navigate("/");
                  }}
                >
                  {t("decide.home")}
                </button>
              </footer>
            </>
          )}
        </Show>
        <Show when={summary() && ready()}>
          <div class="ds-b">
            <h2 class="ds-q">{t("decide.summary_title")}</h2>
            <p class="ds-ctx">{t("decide.sub", { n: answered().length })}</p>
            <Show when={opened().length > 0}>
              <p class="ds-ctx">{t("ds.opened", { n: opened().length })}</p>
            </Show>
            <For each={group("accepted")}>
              {(list) => (
                <section class="ds-grp">
                  <h3>
                    {t("decide.g_accepted")} <span class="num">{list.length}</span>
                  </h3>
                  <ul class="ds-sum">
                    <For each={openAccepted() ? list : list.slice(0, SHOWN)}>
                      {(d) => (
                        <li>
                          <span title={decisionTitle(d)}>{short(decisionTitle(d))}</span>
                          <b>{short(answerOf(d), 40)}</b>
                        </li>
                      )}
                    </For>
                  </ul>
                  <Show when={list.length > SHOWN && !openAccepted()}>
                    <button class="btn ghost sm" type="button" onClick={() => setOpenAccepted(true)}>
                      {t("decide.more_same", { n: list.length - SHOWN })}
                    </button>
                  </Show>
                </section>
              )}
            </For>
            <For each={group("own")}>
              {(list) => (
                <section class="ds-grp">
                  <h3>
                    {t("decide.g_own")} <span class="num">{list.length}</span>
                  </h3>
                  <ul class="ds-sum">
                    <For each={list}>
                      {(d) => (
                        <li>
                          <span class="ds-own">
                            <span title={decisionTitle(d)}>{short(decisionTitle(d))}</span>
                            <small>
                              {t("decide.was", {
                                text: short(shownOption(say(d.recommended ?? d.action)), 50),
                              })}
                            </small>
                          </span>
                          <b>{short(answerOf(d), 40)}</b>
                          <button class="btn ghost sm" type="button" onClick={() => change(d)}>
                            {t("decide.change")}
                          </button>
                        </li>
                      )}
                    </For>
                  </ul>
                </section>
              )}
            </For>
            <For each={group("later")}>
              {(list) => (
                <section class="ds-grp">
                  <h3>
                    {t("decide.g_later")} <span class="num">{list.length}</span>
                  </h3>
                  <ul class="ds-sum">
                    <For each={list}>
                      {(d) => (
                        <li>
                          <span title={decisionTitle(d)}>{short(decisionTitle(d))}</span>
                          <b>{t("decide.tomorrow")}</b>
                        </li>
                      )}
                    </For>
                  </ul>
                </section>
              )}
            </For>
          </div>
          <footer class="ds-f ds-f2">
            <button
              class="btn primary"
              type="button"
              ref={ok}
              disabled={answered().length === 0 && opened().length === 0}
              onClick={apply}
            >
              {answered().length === 0
                ? t("ds.open")
                : t(answered().length === 1 ? "decide.apply_1" : "decide.apply_n", { n: answered().length })}
            </button>
            <button class="btn ghost" type="button" onClick={close}>
              {t("decide.cancel_none")}
            </button>
            <small class="ds-ctx">{t("decide.undo_note")}</small>
          </footer>
        </Show>
        <Show when={!summary() && applied() === null && ready() && pageOnly()}>
          {(w) => (
            <>
              <div class="ds-b">
                <h2 class="ds-q">
                  <Code text={titleOf(w())} />
                </h2>
              </div>
              <footer class="ds-f ds-f2">
                <button class="btn primary" type="button" ref={ok} onClick={() => openLater(w())}>
                  {t("ds.open")}
                </button>
                <button class="btn ghost" type="button" onClick={skip}>
                  {t("ds.skip")}
                </button>
              </footer>
            </>
          )}
        </Show>
        <Show when={!summary() && applied() === null && ready() && current()}>
          {(d) => (
            <>
              <div class="ds-b">
                <Show
                  when={anyMergeOf(d())}
                  keyed
                  fallback={
                    <h2 class="ds-q">
                      <Code text={asked(d())} />
                    </h2>
                  }
                >
                  {(m) => <MergeAsk d={d()} m={m} onAnswer={(choice, note) => choose(d(), choice, note)} />}
                </Show>
                <Show when={mode() === "ask" && !anyMergeOf(d())}>
                  <Show
                    when={framing(d()) ? questionsOf(d())[qi()] : undefined}
                    fallback={
                      <div class="ds-rec">
                        <small>{t("decide.recommended")}</small>
                        <b>{shownOption(say(d().recommended ?? d().action))}</b>
                      </div>
                    }
                  >
                    {(q) => (
                      <>
                        <Show when={questionsOf(d()).length > 1}>
                          <span class="num">
                            {t("decide.of", { i: qi() + 1, n: questionsOf(d()).length })}
                          </span>
                        </Show>
                        <Choices d={d()} k={qi()} q={q()} bare />
                      </>
                    )}
                  </Show>
                  <Show when={whyOf(d())}>
                    {(why) => (
                      <section class="ds-why">
                        <h3>{t("decide.why")}</h3>
                        <p>{why()}</p>
                      </section>
                    )}
                  </Show>
                  <Show when={d().if_no}>
                    {(n) => (
                      <section class="ds-why">
                        <h3>{t("decide.what")}</h3>
                        <p>{t("decide.if_no", { text: sayOf(d(), n()) })}</p>
                      </section>
                    )}
                  </Show>
                  <details class="ds-det">
                    <summary>{t("decide.details")}</summary>
                    <Details d={d()} />
                    <p class="ds-ctx">{projectName(d().project) ?? t("drawer.all_projects")}</p>
                  </details>
                </Show>
                <Show when={mode() === "other"}>
                  <div class="ds-opts" role="radiogroup" aria-label={t("decide.other")}>
                    <label class="ds-opt" classList={{ on: pick() === null && !own() }}>
                      <input
                        type="radio"
                        name="ds-pick"
                        checked={pick() === null && !own()}
                        onChange={() => {
                          setPick(null);
                          setOwn("");
                        }}
                      />
                      <span>
                        <b>{shownOption(say(d().recommended ?? d().action))}</b>
                        <small>{t("decide.recommended")}</small>
                      </span>
                    </label>
                    <For each={others(d())}>
                      {(op) => (
                        <label class="ds-opt" classList={{ on: pick() === op && !own() }}>
                          <input
                            type="radio"
                            name="ds-pick"
                            checked={pick() === op && !own()}
                            onChange={() => {
                              setPick(op);
                              setOwn("");
                            }}
                          />
                          <span>
                            <b>{shownOption(say(op))}</b>
                          </span>
                        </label>
                      )}
                    </For>
                  </div>
                  <textarea
                    name="note"
                    class="note"
                    rows="2"
                    aria-label={d().kind === "delivery" ? t("drawer.send_back_note") : t("decide.own")}
                    placeholder={d().kind === "delivery" ? t("drawer.send_back_note") : t("decide.own")}
                    value={own()}
                    onInput={(e) => setOwn(e.currentTarget.value)}
                  />
                </Show>
              </div>
              <Show
                when={mode() === "ask" && !anyMergeOf(d())}
                fallback={
                  <Show
                    when={mode() === "other"}
                    fallback={
                      <footer class="ds-f ds-f2">
                        <button class="btn ghost" type="button" onClick={() => later(d())}>
                          {t("queue.later")}
                        </button>
                      </footer>
                    }
                  >
                    <footer class="ds-f ds-f2">
                      <button class="btn primary" type="button" ref={ok} onClick={() => useThis(d())}>
                        {t("decide.use_this")}
                      </button>
                    </footer>
                  </Show>
                }
              >
                <footer class="ds-f">
                  <button class="btn primary" type="button" ref={ok} onClick={() => next(d())}>
                    {okLabel(d())}
                  </button>
                  <button
                    class="btn"
                    type="button"
                    hidden={framing(d())}
                    disabled={others(d()).length === 0 && d().kind !== "delivery"}
                    onClick={() => setMode("other")}
                  >
                    {d().kind === "delivery" ? t("merge.refuse_open") : t("decide.other")}
                  </button>
                  <button class="btn ghost" type="button" onClick={() => later(d())}>
                    {t("queue.later")}
                  </button>
                </footer>
              </Show>
            </>
          )}
        </Show>
      </section>
    </div>
  );
}

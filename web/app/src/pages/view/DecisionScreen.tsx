import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { decisionTitle, isLeaving, queue, resolve, short, snooze } from "../../decisions";
import type { Decision } from "../../gen/Decision";
import { say, t } from "../../i18n";
import { Code } from "../../rich";
import { Icon } from "../../shell/Icon";
import { Badge } from "../../ui/Badge";
import { Progress } from "../../ui/Progress";
import {
  onScreen,
  openDecision,
  reviewing,
  reviewScope,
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

/** The other answers a decision offers: the options of a question after the recommended one. */
function others(d: Decision): string[] {
  return d.detail.kind === "question" ? d.detail.question.options.slice(1) : [];
}

/** The technical side, folded under "Details": what the page already knows of the decision. */
function Details(props: { d: Decision }) {
  const d = () => props.d.detail;
  return (
    <>
      <Show when={props.d.why}>
        <p class="ds-ctx">{say(props.d.context)}</p>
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
 * One decision at a time, made for the thumb: the question in plain words, the recommendation already chosen and
 * why, what a refusal changes, then "OK / Other choice / Later" at the bottom. Full screen under 640 px, a sheet
 * beyond. In batch mode it walks the whole queue and offers "Accept all".
 */
export default function DecisionScreen() {
  const [choosing, setChoosing] = createSignal(false);
  const [sendingBack, setSendingBack] = createSignal(false);
  const [note, setNote] = createSignal("");
  let ok: HTMLButtonElement | undefined;

  const waiting = createMemo(() =>
    reviewing()
      ? queue().filter(
          (d) =>
            onScreen(d) &&
            !isLeaving(d.id) &&
            (reviewScope() === null || (d.project ?? "") === reviewScope()),
        )
      : queue().filter((d) => d.id === openDecision() && !isLeaving(d.id)),
  );
  // The walk: the questions as they stood when it began, the answers staged until "Apply".
  const [items] = createSignal<Decision[]>(reviewing() ? waiting() : []);
  const [index, setIndex] = createSignal(0);
  const [staged, setStaged] = createSignal<Record<string, Staged>>({});
  const total = () => items().length;
  const summary = () => reviewing() && index() >= total();
  const current = () => (reviewing() ? items()[index()] : waiting()[0]);
  const acceptable = () =>
    (reviewing() ? items().slice(index()) : waiting()).filter((d) => !d.outside_envelope);
  const close = () => {
    setReviewing(false);
    setReviewScope(null);
    setOpenDecision(null);
  };
  const reset = () => {
    setChoosing(false);
    setSendingBack(false);
    setNote("");
    queueMicrotask(() => ok?.focus());
  };
  createEffect(() => {
    if (reviewing() ? total() === 0 : !current()) close();
  });
  const stage = (d: Decision, answer: Staged) => {
    setStaged((s) => ({ ...s, [d.id]: answer }));
    setIndex(index() + 1);
    reset();
  };

  const accept = (d: Decision) => {
    if (reviewing()) return stage(d, { choice: null, note: null, later: false });
    resolve([d]);
    close();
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
    setIndex(Math.max(0, index() - 1));
    reset();
  };
  const answerOf = (d: Decision): string => {
    const a = staged()[d.id];
    return a?.later ? t("queue.later") : say(a?.choice ?? d.recommended ?? d.action);
  };
  const apply = () => {
    for (const d of items()) {
      const a = staged()[d.id];
      if (!a) continue;
      if (a.later) snooze([d]);
      else resolve([d], a.choice, a.note);
    }
    close();
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      return;
    }
    const d = current();
    const interactive =
      e.target instanceof HTMLElement &&
      e.target.closest("button, a, input, textarea, summary, [contenteditable]");
    if (e.key === "Enter" && d && !summary() && !interactive && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      accept(d);
    }
  };
  onMount(() => {
    document.addEventListener("keydown", onKey);
    queueMicrotask(() => ok?.focus());
  });
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const position = () => Math.min(index() + 1, total());

  return (
    <div class="ds-scrim" onClick={(e) => e.target === e.currentTarget && close()}>
      <section class="ds" role="dialog" aria-modal="true" aria-label={t("drawer.aria")}>
        <header class="ds-h">
          <Badge status="you" />
          <Show when={reviewing() && total() > 1}>
            <span class="num">
              {summary() ? t("decide.summary") : t("decide.of", { i: position(), n: total() })}
            </span>
            <Progress
              pct={(Math.min(index(), total()) / total()) * 100}
              status="run"
              label={t("decide.of", { i: position(), n: total() })}
            />
          </Show>
          <span class="sp" />
          <Show when={reviewing() && !summary() && acceptable().length > 1}>
            <button class="btn sm" type="button" onClick={acceptAll}>
              {t("decide.accept_all", { n: acceptable().length })}
            </button>
          </Show>
          <button class="btn ghost icon sm" type="button" title={t("drawer.close")} onClick={close}>
            <Icon name="x" />
          </button>
        </header>
        <Show when={summary()}>
          <div class="ds-b">
            <h2 class="ds-q">{t("decide.summary_title")}</h2>
            <ul class="ds-sum">
              <For each={items().filter((d) => staged()[d.id])}>
                {(d) => (
                  <li>
                    <span title={decisionTitle(d)}>{short(decisionTitle(d))}</span>
                    <b>{answerOf(d)}</b>
                  </li>
                )}
              </For>
            </ul>
          </div>
          <footer class="ds-f">
            <button class="btn primary" type="button" ref={ok} onClick={apply}>
              {t("decide.apply")}
            </button>
            <button class="btn" type="button" onClick={back}>
              {t("decide.back")}
            </button>
            <button class="btn ghost" type="button" onClick={close}>
              {t("decide.cancel")}
            </button>
          </footer>
        </Show>
        <Show when={!summary() && current()}>
          {(d) => (
            <>
              <div class="ds-b">
                <h2 class="ds-q">
                  <Code text={decisionTitle(d())} />
                </h2>
                <div class="ds-rec">
                  <small>{t("decide.recommended")}</small>
                  <b>{say(d().recommended ?? d().action)}</b>
                  <p>{d().why ? say(d().why ?? "") : say(d().context)}</p>
                </div>
                <Show when={d().if_no}>
                  {(n) => <p class="ds-no">{t("decide.if_no", { text: say(n()) })}</p>}
                </Show>
                <Show when={choosing()}>
                  <div class="ds-opts" role="group" aria-label={t("decide.other")}>
                    <For each={others(d())}>
                      {(op) => (
                        <button class="btn" type="button" onClick={() => choose(d(), op)}>
                          {say(op)}
                        </button>
                      )}
                    </For>
                    <Show when={d().kind === "delivery"}>
                      <button class="btn" type="button" onClick={() => setSendingBack(true)}>
                        {t("drawer.send_back")}
                      </button>
                    </Show>
                  </div>
                </Show>
                <Show when={sendingBack()}>
                  <textarea
                    class="note"
                    rows="3"
                    placeholder={t("drawer.send_back_note")}
                    value={note()}
                    onInput={(e) => setNote(e.currentTarget.value)}
                    ref={(el) => queueMicrotask(() => el.focus())}
                  />
                  <button
                    class="btn primary"
                    type="button"
                    disabled={!note().trim()}
                    onClick={() => choose(d(), "send_back", note().trim())}
                  >
                    {t("drawer.send_back_go")}
                  </button>
                </Show>
                <details class="ds-det">
                  <summary>{t("decide.details")}</summary>
                  <Details d={d()} />
                  <p class="ds-ctx">{projectName(d().project) ?? t("drawer.all_projects")}</p>
                </details>
              </div>
              <footer class="ds-f">
                <button class="btn primary" type="button" ref={ok} onClick={() => accept(d())}>
                  {t("decide.ok")}
                </button>
                <Show when={others(d()).length > 0 || d().kind === "delivery"}>
                  <button
                    class="btn"
                    type="button"
                    aria-expanded={choosing()}
                    onClick={() => setChoosing(!choosing())}
                  >
                    {t("decide.other")}
                  </button>
                </Show>
                <button class="btn ghost" type="button" onClick={() => later(d())}>
                  {t("queue.later")}
                </button>
                <Show when={reviewing() && index() > 0}>
                  <button class="btn ghost" type="button" onClick={back}>
                    {t("decide.back")}
                  </button>
                </Show>
              </footer>
            </>
          )}
        </Show>
      </section>
    </div>
  );
}

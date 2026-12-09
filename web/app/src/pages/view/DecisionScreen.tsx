import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { decisionTitle, isLeaving, queue, resolve, snooze } from "../../decisions";
import type { Decision } from "../../gen/Decision";
import { say, t } from "../../i18n";
import { Code } from "../../rich";
import { Icon } from "../../shell/Icon";
import { Badge } from "../../ui/Badge";
import { onScreen, openDecision, reviewing, setOpenDecision, setReviewing } from "./openDecision";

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
        <p class="ds-ctx">{props.d.context}</p>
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
  const [total, setTotal] = createSignal(0);
  const [choosing, setChoosing] = createSignal(false);
  const [sendingBack, setSendingBack] = createSignal(false);
  const [note, setNote] = createSignal("");
  let ok: HTMLButtonElement | undefined;

  const waiting = createMemo(() =>
    reviewing()
      ? queue().filter((d) => onScreen(d) && !isLeaving(d.id))
      : queue().filter((d) => d.id === openDecision() && !isLeaving(d.id)),
  );
  const current = () => waiting()[0];
  const acceptable = () => waiting().filter((d) => !d.outside_envelope);
  onMount(() => setTotal(waiting().length));
  const close = () => {
    setReviewing(false);
    setOpenDecision(null);
  };
  const reset = () => {
    setChoosing(false);
    setSendingBack(false);
    setNote("");
    queueMicrotask(() => ok?.focus());
  };
  createEffect(() => {
    if (!current()) close();
  });
  // The next decision of a batch takes the place of the one settled.
  const next = () => {
    if (!reviewing()) close();
    else reset();
  };

  const accept = (d: Decision) => {
    resolve([d]);
    next();
  };
  const later = (d: Decision) => {
    snooze([d]);
    next();
  };
  const choose = (d: Decision, option: string, text: string | null = null) => {
    resolve([d], option, text);
    next();
  };
  const acceptAll = () => {
    const list = acceptable();
    if (list.length === 0) return;
    resolve(list);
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
    if (e.key === "Enter" && d && !interactive && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      accept(d);
    }
  };
  onMount(() => {
    document.addEventListener("keydown", onKey);
    queueMicrotask(() => ok?.focus());
  });
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const position = () => Math.min(Math.max(1, total() - waiting().length + 1), total());

  return (
    <div class="ds-scrim" onClick={(e) => e.target === e.currentTarget && close()}>
      <section class="ds" role="dialog" aria-modal="true" aria-label={t("drawer.aria")}>
        <header class="ds-h">
          <Badge status="you" />
          <Show when={reviewing() && total() > 1}>
            <span class="num">{t("decide.of", { i: position(), n: total() })}</span>
          </Show>
          <span class="sp" />
          <Show when={reviewing() && acceptable().length > 1}>
            <button class="btn sm" type="button" onClick={acceptAll}>
              {t("decide.accept_all", { n: acceptable().length })}
            </button>
          </Show>
          <button class="btn ghost icon sm" type="button" title={t("drawer.close")} onClick={close}>
            <Icon name="x" />
          </button>
        </header>
        <Show when={current()}>
          {(d) => (
            <>
              <div class="ds-b">
                <h2 class="ds-q">
                  <Code text={decisionTitle(d())} />
                </h2>
                <div class="ds-rec">
                  <small>{t("decide.recommended")}</small>
                  <b>{say(d().recommended ?? d().action)}</b>
                  <p>{d().why ? say(d().why ?? "") : d().context}</p>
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
                  <p class="ds-ctx">{d().project ?? t("drawer.all_projects")}</p>
                </details>
              </div>
              <footer class="ds-f">
                <button class="btn primary" type="button" ref={ok} onClick={() => accept(d())}>
                  {t("decide.ok")}
                </button>
                <button
                  class="btn"
                  type="button"
                  disabled={others(d()).length === 0 && d().kind !== "delivery"}
                  aria-expanded={choosing()}
                  onClick={() => setChoosing(!choosing())}
                >
                  {t("decide.other")}
                </button>
                <button class="btn ghost" type="button" onClick={() => later(d())}>
                  {t("queue.later")}
                </button>
              </footer>
            </>
          )}
        </Show>
      </section>
    </div>
  );
}

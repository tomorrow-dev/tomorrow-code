import { createSignal, For, Show } from "solid-js";
import { send, state } from "../../data";
import { resolve } from "../../decisions";
import type { Decision } from "../../gen/Decision";
import type { Question } from "../../gen/Question";
import { say, t } from "../../i18n";
import {
  blank,
  isSelected,
  type Pick,
  questionsOf,
  replyOf,
  settledAlready,
  waitingQuestions,
} from "./choices";

const [picked, setPicked] = createSignal<Record<string, Pick>>({});

/** An option without the link of its mockup, which its preview shows instead. */
/** A capture not taken yet leaves no broken image. */
const hide = (e: Event & { currentTarget: HTMLImageElement }) => {
  e.currentTarget.style.display = "none";
};
const label = (option: string): string => option.replace(/\s*\(\/a\/[0-9a-zA-Z]+\)\s*$/, "");
const keyOf = (d: Decision, k: number) => `${d.id}#${k}`;

const pickOf = (d: Decision, k: number): Pick => picked()[keyOf(d, k)] ?? blank;
const setPick = (d: Decision, k: number, p: Pick) => setPicked((s) => ({ ...s, [keyOf(d, k)]: p }));

/**
 * Sends every answer of a decision: the other questions of a framing first, the one that carries it last. A question
 * the delay settled while the person read it is not sent again.
 */
export function answer(d: Decision): void {
  const waiting = waitingQuestions(state.decisions);
  questionsOf(d).forEach((q, k) => {
    if (k === 0) return;
    const r = replyOf(pickOf(d, k));
    if (settledAlready(q, r, waiting)) return;
    void send({
      cmd: "resolve_decision",
      id: q.id,
      choice: r.choice ?? q.options[0] ?? null,
      note: r.note,
      edited: null,
    });
  });
  const r = replyOf(pickOf(d, 0));
  const head = questionsOf(d)[0];
  if (head && settledAlready(head, r, waiting)) return;
  resolve([d], r.choice, r.note);
}

/**
 * All the answers of one question, the recommended one selected and marked above its words, then "Other…" with a
 * free field. The text of an answer takes the whole width; the mark never shares a narrow column with it. `bare`
 * leaves the question out when the screen already asks it as its title.
 */
export function Choices(props: { d: Decision; k: number; q: Question; bare?: boolean }) {
  const p = () => pickOf(props.d, props.k);
  const name = () => `q${props.d.id}-${props.k}`;
  return (
    <div class="qz" role="radiogroup" aria-label={say(props.q.text)}>
      <Show when={!props.bare}>
        <b>{say(props.q.text)}</b>
      </Show>
      <For each={props.q.options}>
        {(op, j) => (
          <label>
            <input
              type="radio"
              name={name()}
              checked={isSelected(p(), op, j())}
              onChange={() =>
                setPick(props.d, props.k, { choice: j() === 0 ? null : op, other: false, note: "" })
              }
            />
            <span class="qz-t">
              <Show when={j() === 0 && (props.d.kind === "scoping" || props.d.recommended != null)}>
                <span class="rec">{t("decide.recommended")}</span>
              </Show>
              <span class="qz-x">{say(label(op))}</span>
              <Show when={props.q.previews?.find((p) => p.option === op)}>
                {(p) => (
                  <span class="qz-mock">
                    <img src={p().desktop} alt={t("decide.mockup_desktop")} loading="lazy" onError={hide} />
                    <img
                      class="m"
                      src={p().mobile}
                      alt={t("decide.mockup_mobile")}
                      loading="lazy"
                      onError={hide}
                    />
                    <a href={p().link} target="_blank" rel="noopener" onClick={(e) => e.stopPropagation()}>
                      {t("decide.open_mockup")}
                    </a>
                  </span>
                )}
              </Show>
            </span>
          </label>
        )}
      </For>
      <label>
        <input
          type="radio"
          name={name()}
          checked={p().other}
          onChange={() => setPick(props.d, props.k, { choice: null, other: true, note: p().note })}
        />
        <span class="qz-t">
          <span class="qz-x">{t("decide.other_answer")}</span>
          <Show when={p().other}>
            <input
              name="other"
              class="qz-free"
              type="text"
              placeholder={t("decide.other_hint")}
              aria-label={t("decide.other_answer")}
              value={p().note}
              onInput={(e) =>
                setPick(props.d, props.k, { choice: null, other: true, note: e.currentTarget.value })
              }
              ref={(el) => queueMicrotask(() => el.focus())}
            />
          </Show>
        </span>
      </label>
    </div>
  );
}

import { For } from "solid-js";
import { state } from "../../data";
import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { answer, Choices } from "../view/Answers";
import { questionsOf } from "../view/choices";

/** The questions this session parked in the queue, answered here under the same id: one answer settles them everywhere. */
export function TicketQuestions(props: { d: SessionDetail }) {
  const asked = () =>
    state.decisions.filter(
      (x) => x.session === props.d.head.id && x.id.startsWith("inbox/") && questionsOf(x).length > 0,
    );
  return (
    <For each={asked()}>
      {(q) => (
        <div class="card">
          <For each={questionsOf(q)}>{(one, k) => <Choices d={q} k={k()} q={one} />}</For>
          <button type="button" class="btn primary" onClick={() => answer(q)}>
            {t("decide.ok")}
          </button>
        </div>
      )}
    </For>
  );
}

import { createEffect, createSignal, lazy, Show, Suspense } from "solid-js";
import { t } from "../i18n";
import { Icon } from "../shell/Icon";
import { type Act, activityOpen, acts, markOf, runningCount, toggleActivity, unread } from "./store";

/** The tick, the spinner or the cross after the element an action changes: `<ActMark target="autonomy" />`. */
export function ActMark(props: { target: string }) {
  return (
    <Show when={markOf(props.target)}>
      {(state) => (
        <span
          class="act-mark"
          classList={{ run: state() === "running", bad: state() === "refused" }}
          role="img"
          aria-label={t(`act.${state()}` as const)}
        >
          <Icon name={state() === "done" ? "check" : state() === "refused" ? "alert" : "history"} />
        </span>
      )}
    </Show>
  );
}

const stateKey = (a: Act) => `act.${a.state}` as const;

/** The bell at the top of the rail: a dot with the number of unseen refusals; it opens the history in the panel. */
export function Bell() {
  return (
    <button
      type="button"
      class="bell"
      classList={{ busy: runningCount() > 0 }}
      aria-expanded={activityOpen()}
      aria-label={t("act.title")}
      title={`${t("act.title")} (Alt A)`}
      onClick={toggleActivity}
    >
      <Icon name="bell" />
      <Show when={unread() > 0}>
        <span class="bell-n">{unread()}</span>
      </Show>
    </button>
  );
}

const History = lazy(() => import("./History"));

/** The live region that says each action, and the history under the bell, loaded the first time it opens. */
export function Activity() {
  const last = () => acts()[0];
  const [wanted, setWanted] = createSignal(false);
  createEffect(() => activityOpen() && setWanted(true));
  return (
    <>
      <p class="sr" role="status" aria-live="polite">
        <Show when={last()}>
          {(a) => `${a().label} : ${t(stateKey(a()))}${a().reason ? `. ${a().reason}` : ""}`}
        </Show>
      </p>
      <Show when={wanted()}>
        <Suspense>
          <History />
        </Suspense>
      </Show>
    </>
  );
}

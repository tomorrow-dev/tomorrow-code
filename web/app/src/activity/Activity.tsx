import { createEffect, createSignal, lazy, onMount, Show, Suspense } from "solid-js";
import { asksYou, state } from "../data";
import type { DecidedForYou } from "../gen/DecidedForYou";
import { say, t } from "../i18n";
import { Icon } from "../shell/Icon";
import {
  type Act,
  activityOpen,
  acts,
  decided,
  markOf,
  refreshDecided,
  runningCount,
  toggleActivity,
  unread,
  unseen,
} from "./store";

/** The informations of the daemon: they wait for no answer, the bell keeps them. */
export const notices = () => state.decisions.filter((d) => !asksYou(d));

/** « Question : choix » in words, for a line or a toast. */
export const decidedText = (d: DecidedForYou): string =>
  d.chosen ? `${say(d.title)} : ${say(d.chosen)}` : say(d.title);

const unreadAll = () =>
  unread() +
  decided().filter((d) => unseen(d.at)).length +
  notices().filter((d) => unseen(d.created_at)).length;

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

/** The bell at the top of the rail: a dot with the number of what is unseen; it opens the history in the panel. */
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
      <Show when={unreadAll() > 0}>
        <span class="bell-n">{unreadAll()}</span>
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
  createEffect(() => activityOpen() && void refreshDecided());
  onMount(() => void refreshDecided());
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

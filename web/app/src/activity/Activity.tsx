import { createEffect, createSignal, lazy, onCleanup, onMount, Show, Suspense } from "solid-js";
import { asksYou, send, state } from "../data";
import type { DecidedForYou } from "../gen/DecidedForYou";
import type { Decision } from "../gen/Decision";
import { say, t } from "../i18n";
import { Icon } from "../shell/Icon";
import { inScope, scopedProject, toReview } from "../shell/scope";
import { toast } from "../ui";
import {
  type Act,
  activityOpen,
  decided,
  lastChanged,
  markOf,
  refreshDecided,
  runningCount,
  toggleActivity,
  undoDecided,
  unseen,
} from "./store";

/** The notices the bell showed, kept on its screen once the daemon was told they were read. */
const [read, setRead] = createSignal<Decision[]>([]);

/** The informations of the daemon: they wait for no answer, the bell keeps them. */
export const notices = () => {
  const live = state.decisions.filter((d) => !asksYou(d) && inScope(d.project));
  return [...read().filter((r) => inScope(r.project) && !live.some((d) => d.id === r.id)), ...live];
};

/** The items stopped for the person to relaunch, in scope: they wait for them as a question does. */
export const stopped = () => toReview().filter((i) => i.status === "blocked");

/** What was decided lately, a notice the bell already shows once only. */
export const decidedShown = () => {
  const told = new Set(notices().map((d) => d.id));
  return decided().filter((d) => !told.has(d.id));
};

/** The words of a merge answer (`merge`, `rework`…), as the buttons of the merge said them. */
const MERGE_WORDS: Record<string, "merge.merge" | "merge.refuse" | "merge.commit_base" | "merge.stash_base"> =
  {
    merge: "merge.merge",
    rework: "merge.refuse",
    commit_base: "merge.commit_base",
    stash_base: "merge.stash_base",
  };

/** The option chosen, in words. */
export const chosenText = (chosen: string): string => {
  const key = MERGE_WORDS[chosen];
  return key ? t(key) : say(chosen);
};

/** The notices already told to the daemon as read. */
const told = new Set<string>();

/** Opening the bell reads the notices: the daemon settles them, so the decision page no longer shows them. One
 * that offers a retry waits for its answer. */
function acknowledge(): void {
  // Each notice is read once: opening the bell again before the daemon took it out asks nothing twice.
  const seen = state.decisions.filter((d) => !asksYou(d) && d.action !== "daemon.retry" && !told.has(d.id));
  if (seen.length === 0) return;
  for (const d of seen) told.add(d.id);
  setRead((r) => [...r.filter((x) => !seen.some((d) => d.id === x.id)), ...seen]);
  for (const d of seen)
    void send({ cmd: "resolve_decision", id: d.id, choice: d.action, note: null, edited: null });
}

/** « Question : choix » in words, for a line or a toast. */
export const decidedText = (d: DecidedForYou): string =>
  d.chosen ? `${say(d.title)} : ${chosenText(d.chosen)}` : say(d.title);

/** The badge counts the unread news of the feed only: what was decided for you, the informations and the stops; what
 * the person did is not news to them. */
const unreadAll = () =>
  decidedShown().filter((d) => !d.by_you && unseen(d.at)).length +
  notices().filter((d) => unseen(d.created_at)).length +
  stopped().filter((i) => unseen(i.updated_at)).length;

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

/** The bell at the top of the rail: a dot while something is unseen, its number in its label; it opens the history in the panel. */
export function Bell() {
  return (
    <button
      type="button"
      class="bell"
      classList={{ busy: runningCount() > 0 }}
      aria-expanded={activityOpen()}
      aria-label={unreadAll() > 0 ? t("act.title_new", { n: unreadAll() }) : t("act.title")}
      title={`${unreadAll() > 0 ? t("act.title_new", { n: unreadAll() }) : t("act.title")} (Alt A)`}
      onClick={toggleActivity}
    >
      <Icon name="bell" />
      {/* A dot, not a number: the news are not decisions, a count beside « N décisions t'attendent » would contradict it. */}
      <Show when={unreadAll() > 0}>
        <span class="bell-n" />
      </Show>
    </button>
  );
}

const History = lazy(() => import("./History"));

/** A question whose recommendation applied by itself leaves the queue: what the delay decided is read again. */
const SETTLE_READ_MS = 1500;

/** The live region that says each action, and the history under the bell, loaded the first time it opens. */
export function Activity() {
  const [wanted, setWanted] = createSignal(false);
  createEffect(() => activityOpen() && setWanted(true));
  createEffect(() => activityOpen() && void refreshDecided(scopedProject()));
  createEffect(() => activityOpen() && acknowledge());
  onMount(() => void refreshDecided(scopedProject()));
  let timed = new Set<string>();
  let reading: ReturnType<typeof setTimeout> | undefined;
  createEffect(() => {
    const now = new Set(state.decisions.filter((d) => d.due_at !== undefined).map((d) => d.id));
    const left = [...timed].some((id) => !now.has(id));
    timed = now;
    if (!left) return;
    clearTimeout(reading);
    reading = setTimeout(async () => {
      const d = (await refreshDecided(scopedProject())).find((x) => !x.by_you);
      if (d) toast(t("act.decided_toast", { what: decidedText(d) }), { undo: () => void undoDecided(d) });
    }, SETTLE_READ_MS);
  });
  onCleanup(() => clearTimeout(reading));
  return (
    <>
      <p class="sr" role="status" aria-live="polite">
        <Show when={lastChanged()}>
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

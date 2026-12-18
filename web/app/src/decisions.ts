import { createEffect, createMemo, createRoot, createSignal, on, onCleanup, untrack } from "solid-js";
import { act } from "./activity/store";
import { asksYou, loadState, refusalQuiet, state } from "./data";
import { itemOfTicket } from "./doing/rules";
import { projectName } from "./format";
import type { Decision } from "./gen/Decision";
import { say, t } from "./i18n";
import { navigate } from "./router";
import { settleHere, unsettle } from "./settling";
import { inScope } from "./shell/scope";

const LEAVE_MS = 280;

/**
 * In the desktop shell (a Chromium app window), what happens out of sight is a system notification, outside the
 * quiet hours of the channels (`channels.quietHours`, sent by the daemon); a click opens `open`.
 */
function notify(title: string, body: string, open?: string): void {
  const q = state.settings.quiet_hours;
  const d = new Date();
  const m = d.getHours() * 60 + d.getMinutes();
  if (q && (q.from <= q.to ? m >= q.from && m < q.to : m >= q.from || m < q.to)) return;
  if (!matchMedia("(display-mode: standalone)").matches || !document.hidden || !("Notification" in window))
    return;
  if (Notification.permission === "default") void Notification.requestPermission();
  if (Notification.permission !== "granted") return;
  const n = new Notification(title, { body });
  if (open)
    n.onclick = () => {
      window.focus();
      navigate(open);
    };
}

createRoot(() => {
  const running = new Map<string, string>();
  let primed = false;
  createEffect(() => {
    if (loadState() !== "ready") return;
    const now = new Map<string, string>();
    for (const r of state.routines) {
      for (const run of r.runs) {
        if (run.outcome === "running") now.set(run.session, r.prompt);
        else if (primed && running.has(run.session))
          notify(
            t(run.outcome === "failed" ? "plan.notify_failed" : "plan.notify_done"),
            r.prompt.split("\n")[0] ?? "",
            `/session?s=${run.session}`,
          );
      }
    }
    running.clear();
    for (const [k, v] of now) running.set(k, v);
    primed = true;
  });
});

const [gone, setGone] = createSignal<ReadonlySet<string>>(new Set());
const [leaving, setLeaving] = createSignal<ReadonlySet<string>>(new Set());
const [flash, setFlash] = createSignal<string | null>(null);

const without = (s: ReadonlySet<string>, ids: string[]) => new Set([...s].filter((id) => !ids.includes(id)));
const withIds = (s: ReadonlySet<string>, ids: string[]) => new Set([...s, ...ids]);

export const isLeaving = (id: string): boolean => leaving().has(id);
export const flashed = flash;

// New decisions that arrive while the user reads the queue wait in a pill instead of pushing the rows.
const [held, setHeld] = createSignal<ReadonlySet<string>>(new Set());
const [reading, setReading] = createSignal(false);

export { setReading };
export const heldCount = (): number => held().size;
export function releaseHeld(): void {
  setHeld(new Set<string>());
}

/** Queue in scope, highest impact first, without the decisions already settled and waiting for their undo delay. */
export const queue = createRoot(() => {
  const known = new Set<string>();
  let primed = false;
  createEffect(() => {
    const ids = state.decisions.map((d) => d.id);
    if (!primed) {
      if (loadState() !== "ready") return;
      for (const id of ids) known.add(id);
      primed = true;
      return;
    }
    const fresh = ids.filter((id) => !known.has(id));
    for (const id of fresh) known.add(id);
    if (fresh.length > 0) notify("tmrw", t("ctx.waiting_n", { n: fresh.length }));
    if (fresh.length > 0 && reading()) setHeld((s) => withIds(s, fresh));
  });
  createEffect(() => {
    if (!reading()) releaseHeld();
  });
  return createMemo(() =>
    state.decisions
      .filter(
        (d) =>
          (!d.project || state.projects.some((p) => p.id === d.project)) &&
          inScope(d.project) &&
          !gone().has(d.id) &&
          !held().has(d.id),
      )
      .sort((a, b) => b.impact - a.impact),
  );
});

/** Settles at once on screen (the row slides out), and really sends after the undo delay, through the activity line. */
export function settle(
  list: Decision[],
  message: string,
  command: (d: Decision) => Promise<string | null>,
  ms = 6000,
): void {
  const ids = list.map((d) => d.id);
  void act({
    label: message,
    holdMs: ms,
    apply: () => {
      settleHere(list.map((d) => ({ id: d.id, item: `${d.project ?? ""}#${itemOfTicket(d.ticket) ?? ""}` })));
      setLeaving((s) => withIds(s, ids));
      const gone = setTimeout(() => {
        setGone((s) => withIds(s, ids));
        setLeaving((s) => without(s, ids));
      }, LEAVE_MS);
      return () => {
        unsettle(ids);
        clearTimeout(gone);
        setGone((s) => without(s, ids));
        setLeaving((s) => without(s, ids));
        setFlash(ids[0] ?? null);
        setTimeout(() => setFlash(null), 1500);
      };
    },
    run: async () => (await Promise.all(list.map(command))).find((reason) => reason !== null) ?? null,
  });
}

/** The answers that send a merge back to the agent instead of merging it. */
const SENT_BACK = new Set(["rework", "send_back"]);

/** How long a merge accepted here reads as checked on its own, until the daemon says so (`step.checking`). */
const MERGE_CHECK_MS = 15_000;
/** The items whose merge the person accepted here, `project#id`: when, and the step it merges (0 when unknown). */
const [merging, setMerging] = createSignal<ReadonlyMap<string, { at: number; step: number }>>(new Map());

/** Remembers the merges among `list` the person accepted: the board says they are checked before they land. */
function accepted(list: Decision[], choice: (d: Decision) => string | null): void {
  const now = Date.now();
  const merges = list
    .filter((d) => d.kind === "delivery" && !SENT_BACK.has(choice(d) ?? ""))
    .map(
      (d) =>
        [
          `${d.project ?? ""}#${itemOfTicket(d.ticket) ?? ""}`,
          { at: now, step: d.detail.kind === "merge" ? d.detail.step : 0 },
        ] as const,
    );
  if (merges.length > 0) setMerging((m) => new Map([...m, ...merges]));
}

/**
 * The merge of the item was accepted and the daemon checks the project before it lands: the step it merges is not
 * merged yet, the item neither stopped nor delivered, and no question of the inbox asks for it any more.
 */
export function mergeChecking(item: {
  project: string;
  id: string;
  status: string;
  steps: { state: string; checking?: boolean }[];
}): boolean {
  if (item.steps.some((s) => s.checking)) return true;
  const m = merging().get(`${item.project}#${item.id}`);
  return (
    m !== undefined &&
    Date.now() - m.at < MERGE_CHECK_MS &&
    item.status !== "blocked" &&
    item.status !== "done" &&
    (m.step > 0 ? item.steps[m.step - 1]?.state !== "done" : item.status !== "test") &&
    !state.decisions.some(
      (d) => asksYou(d) && d.project === item.project && itemOfTicket(d.ticket) === item.id,
    )
  );
}

/** Message shown once a decision is settled: what really happened, a merge refused said as such. */
const done = (d: Decision, choice: string | null = null): string =>
  d.kind === "delivery" && choice && SENT_BACK.has(choice)
    ? t("done.delivery_back")
    : t(`done.${d.kind}` as const, { action: say(d.action) });

export function resolve(
  list: Decision[],
  choice: string | null = null,
  note: string | null = null,
  edited: string | null = null,
): void {
  const first = list[0];
  accepted(list, () => choice);
  settle(
    list,
    list.length === 1 && first ? done(first, choice) : t("queue.settled_many", { n: list.length }),
    (d) => refusalQuiet({ cmd: "resolve_decision", id: d.id, choice, note, edited }),
  );
}

/** What a person decided for one question of a walk: an answer (`choice` null = the suggestion), or later. */
export interface Answered {
  d: Decision;
  later: boolean;
  choice: string | null;
  note: string | null;
}

/** All the answers of a walk applied at once, behind one "Undo". */
export function settleAnswers(list: Answered[]): void {
  const by = new Map(list.map((a) => [a.d.id, a]));
  const [one] = list;
  accepted(
    list.filter((a) => !a.later).map((a) => a.d),
    (d) => by.get(d.id)?.choice ?? null,
  );
  settle(
    list.map((a) => a.d),
    list.length === 1 && one && !one.later
      ? done(one.d, one.choice)
      : t("queue.settled_many", { n: list.length }),
    (d) => {
      const a = by.get(d.id);
      return a?.later
        ? refusalQuiet({ cmd: "snooze_decision", id: d.id })
        : refusalQuiet({
            cmd: "resolve_decision",
            id: d.id,
            choice: a?.choice ?? null,
            note: a?.note ?? null,
            edited: null,
          });
    },
    8000,
  );
}

/** How often a decision on screen asks again for its delay to wait; the daemon holds it five minutes each time. */
const HOLD_EVERY_MS = 120_000;
/** How long the daemon holds a decision each time (`HOLD_MS` of the daemon). */
const HELD_MS = 5 * 60_000;
/** A suggestion read at length still answers by itself, at most this long after the delay it had when first seen. */
const HOLD_CAP_MS = 15 * 60_000;
/** The delay each decision had when this tab first saw it, in milliseconds: the holds stop past it plus the cap. */
const firstDue = new Map<string, number>();

/**
 * While the person reads `list` (in a component), the suggestions due soon wait: the delay does not answer for them.
 * Only while the page is in sight, and never more than `HOLD_CAP_MS` past the delay first seen: a tab left open on
 * a question does not keep it waiting for ever.
 */
export function holdWhileRead(list: () => Decision[]): void {
  const hold = () => {
    if (document.visibilityState !== "visible") return;
    const now = Date.now();
    for (const d of untrack(list)) {
      if (d.due_at === undefined || d.due_at === null) continue;
      const first = firstDue.get(d.id) ?? d.due_at * 1000;
      firstDue.set(d.id, first);
      if (now + HELD_MS <= first + HOLD_CAP_MS) void refusalQuiet({ cmd: "hold_decision", id: d.id });
    }
  };
  createEffect(
    on(
      () =>
        list()
          .map((d) => d.id)
          .join(),
      hold,
    ),
  );
  const timer = setInterval(hold, HOLD_EVERY_MS);
  document.addEventListener("visibilitychange", hold);
  onCleanup(() => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", hold);
  });
}

/** "Later" brings the decision back tomorrow at 9:00. */
export function snooze(list: Decision[]): void {
  settle(list, t("queue.snoozed"), (d) => refusalQuiet({ cmd: "snooze_decision", id: d.id }), 2500);
}

const KIND_WORDS = new Set(["framing", "scoping", "scope", "question", "notice", "drift", "budget", "trust"]);

/** The first sentence of a text, Markdown marks dropped, cut at `max` characters. */
export function firstSentence(text: string, max = 90): string {
  const plain = text
    .replace(/[*_`#>]+/g, "")
    .replace(/\s+/g, " ")
    .trim();
  const cut = /^.*?[.!?…](?=\s|$)/.exec(plain)?.[0] ?? plain;
  return cut.length > max ? `${cut.slice(0, max - 1).trimEnd()}…` : cut;
}

/** A text cut at `max` characters, the whole of it left to the title attribute. */
export const short = (text: string, max = 60): string =>
  text.length > max ? `${text.slice(0, max - 1).trimEnd()}…` : text;

/** Texts the journal already holds in the words of the daemon, said plainly. */
function plain(text: string): string {
  const ended = /^Background session (.+) (finished|failed)\.$/.exec(text.trim());
  if (ended) {
    const title = short(
      (ended[1] ?? "")
        .replace(/[*_`#>]+/g, "")
        .replace(/\([^)]*\)?/g, "")
        .replace(/\s+/g, " ")
        .trim(),
    );
    return t(ended[2] === "failed" ? "decide.task_failed" : "decide.task_done", { title });
  }
  if (/^pilot stopped: a question waits for you/.test(text)) return t("decide.paused");
  if (/^paused until the quota resets/.test(text)) return t("decide.quota_paused");
  return text;
}

/** A text of a decision in the person's words: its project named, never its folder (`/home/sam/work/brained`). */
export function sayOf(d: Pick<Decision, "project">, text: string): string {
  const said = say(text);
  const folder = d.project?.replace(/\/+$/, "");
  return folder?.startsWith("/") ? said.split(folder).join(projectName(folder)) : said;
}

/** What a decision is about in plain words: a title that only repeats its kind ("framing") is replaced by its content. */
export function decisionTitle(d: Decision): string {
  const title = plain(sayOf(d, d.title));
  const bare = KIND_WORDS.has(title.trim().toLowerCase()) || title.trim().toLowerCase() === d.kind;
  if (!bare) return firstSentence(title);
  const det = d.detail;
  const q = det.kind === "scoping" ? det.questions[0] : det.kind === "question" ? det.question : undefined;
  const text =
    (q && q.text.trim().toLowerCase() !== title.trim().toLowerCase() ? q.text : "") ||
    (d.recommended ? say(d.recommended) : "") ||
    q?.options[0] ||
    title;
  return firstSentence(sayOf(d, text));
}

const [minute, setMinute] = createSignal(Date.now());
setInterval(() => setMinute(Date.now()), 30_000);

/** The minutes left before the recommendation applies by itself, at least 1; `null` when the decision waits. */
export function dueIn(d: Decision): number | null {
  if (d.due_at === undefined || d.due_at === null) return null;
  return Math.max(1, Math.ceil((d.due_at * 1000 - minute()) / 60_000));
}

/** Kinds settled on the row itself; scoping and drift open the drawer. */
export const SIMPLE_KINDS = new Set(["delivery", "budget", "trust", "permission", "question"]);

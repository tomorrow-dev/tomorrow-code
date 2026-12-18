import { createSignal } from "solid-js";
import type { DecidedForYou } from "../gen/DecidedForYou";
import type { EveningSummary } from "../gen/EveningSummary";
import { t } from "../i18n";
import { http } from "../net";
import { toast } from "../ui";

export type ActState = "running" | "done" | "refused" | "undone";

/** One line of the activity list. */
export interface Act {
  id: number;
  label: string;
  state: ActState;
  /** The reason of a refusal, in one sentence. */
  reason?: string;
  /** Epoch ms of the start. */
  at: number;
  /** True while "Undo" is offered (before the action is sent, or just after it). */
  undoable: boolean;
  /** The element the action changes: it shows the tick, and is the key of `markOf`. */
  target?: string;
  /** The button that fixes a refusal (besides "Retry"). */
  fix?: { label: string; run: () => void };
}

export interface ActSpec {
  /** What the action does, as a short sentence: « Autonomie réglée sur Prudent ». */
  label: string;
  /** Sends the action. Taken when it resolves to nothing; refused when it resolves to a string (the reason) or `false`, or throws. */
  run: () => Promise<string | boolean | null | undefined> | string | boolean | null | undefined;
  /** Applies the new value on screen at once and returns what puts the old one back: called when refused or undone. */
  apply?: () => () => void;
  /** The inverse of `run`, offered as "Undo" for `undoMs` after the action is taken. */
  undo?: () => Promise<unknown> | unknown;
  undoMs?: number;
  /** Waits this long before sending, with "Undo" offered meanwhile: a cancel then only puts the old value back. */
  holdMs?: number;
  /** Actions of the same key are sent one after the other, in order. */
  key?: string;
  /** The element changed, to tick it: `markOf(target)`. */
  target?: string;
  /** A button that fixes a refusal. */
  fix?: { label: string; run: () => void };
}

const UNDO_MS = 4000;
const TICK_MS = 2500;
const KEEP_LIVE = 8;
const KEEP_SAVED = 100;
const STORAGE = "tmrw.activity";
const SEEN = "tmrw.activity.seen";

function load(): Act[] {
  try {
    const raw = JSON.parse(localStorage.getItem(STORAGE) ?? "[]") as Act[];
    return Array.isArray(raw) ? raw.slice(-KEEP_SAVED) : [];
  } catch {
    return [];
  }
}

function lastSeen(): number {
  try {
    return Number(localStorage.getItem(SEEN)) || 0;
  } catch {
    return 0;
  }
}

const [list, setList] = createSignal<Act[]>([]);
const [open, setOpen] = createSignal(false);
const [ticks, setTicks] = createSignal<Record<string, ActState>>({});
/** The finished actions, newest last: the history the Journal shows under « Mes actions ». */
export const [saved, setSaved] = createSignal<Act[]>(load());
const [seen, setSeen] = createSignal(lastSeen());

export { list as acts, open as activityOpen };

let seq = 0;
const chains = new Map<string, Promise<unknown>>();
const timers = new Map<number, ReturnType<typeof setTimeout>>();
const cancels = new Map<number, () => void>();
const specs = new Map<number, ActSpec>();

/** The finished actions go to the history, bounded, until the daemon keeps them (docs/internal/a-trancher.md). */
function remember(id: number): void {
  const a = list().find((x) => x.id === id);
  if (!a) return;
  const { fix: _fix, ...plain } = a;
  const next = [...saved(), { ...plain, undoable: false }].slice(-KEEP_SAVED);
  setSaved(next);
  try {
    localStorage.setItem(STORAGE, JSON.stringify(next));
  } catch {
    // storage full or denied: the history stays in memory for this session
  }
}

/** The action whose state changed last: what the live region says, even when a newer one was started meanwhile. */
const [spoken, setSpoken] = createSignal<number | null>(null);
export const lastChanged = (): Act | undefined => list().find((a) => a.id === spoken());

function patch(id: number, change: Partial<Act>): void {
  setList((l) => l.map((a) => (a.id === id ? { ...a, ...change } : a)));
  if (change.state) setSpoken(id);
}

function tick(target: string | undefined, state: ActState | null): void {
  if (!target) return;
  setTicks((m) => {
    const { [target]: _old, ...rest } = m;
    return state ? { ...rest, [target]: state } : rest;
  });
  if (state === "done")
    setTimeout(() => {
      if (ticks()[target] !== "done") return;
      setTicks((m) => {
        const { [target]: _gone, ...rest } = m;
        return rest;
      });
    }, TICK_MS);
}

function later(id: number, ms: number, fn: () => void): void {
  clearTimeout(timers.get(id));
  timers.set(id, setTimeout(fn, ms));
}

/** The sends of held actions not yet gone, by line: a page that hides (reload, closed tab, another site) sends them at
 * once, so an action the person took is never lost in its undo delay. */
const waiting = new Map<number, () => void>();

function sendWaiting(): void {
  for (const [id, start] of waiting) {
    clearTimeout(timers.get(id));
    waiting.delete(id);
    start();
  }
}

if (typeof window !== "undefined") window.addEventListener("pagehide", sendWaiting);

/** The state of the element an action targets: `running` while it is sent, `done` for a moment after, `refused`. */
export const markOf = (target: string): ActState | undefined => ticks()[target];
/** Number of actions being sent (the badge on the dot). */
export const runningCount = (): number => list().filter((a) => a.state === "running").length;
/** The refusals the person has not seen yet: the dot on the bell. */
export const unread = (): number => saved().filter((a) => a.state === "refused" && a.at > seen()).length;
/** Whether something dated `secs` (Unix seconds) came after the bell was last opened. */
export const unseen = (secs: number): boolean => secs * 1000 > seen();

/** What the delay decided for the person over the last 24 hours (`/api/summary`), newest first. */
const [decided, setDecided] = createSignal<DecidedForYou[]>([]);

export { decided };

let decidedKnown: Set<string> | null = null;

/** Reads what was decided again, for `project` only when one is given; resolves to the entries that are new since the
 * last read (none the first time). */
export async function refreshDecided(project = ""): Promise<DecidedForYou[]> {
  try {
    const within = project ? `?p=${encodeURIComponent(project)}` : "";
    const res = await http(`/api/summary${within}`, undefined, { background: true });
    if (!res.ok) return [];
    const list = ((await res.json()) as EveningSummary).decided;
    const fresh = decidedKnown ? list.filter((d) => !decidedKnown?.has(d.id)) : [];
    decidedKnown = new Set([...(decidedKnown ?? []), ...list.map((d) => d.id)]);
    setDecided(list);
    return fresh;
  } catch {
    return [];
  }
}

/** « Annuler » on a decision of the delay: reverses its effect when it has an inverse, and asks the question again. */
export function undoDecided(d: DecidedForYou): Promise<boolean> {
  return act({
    label: t("act.decided_undone", { what: d.title }),
    apply: () => {
      const before = decided();
      setDecided((l) => l.filter((x) => x.id !== d.id));
      return () => setDecided(before);
    },
    run: () =>
      post("/api/summary/undo", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ id: d.id }),
      }),
  });
}
/** Opens the history under the bell, which marks everything as seen. */
export function openActivity(): void {
  setOpen(true);
  setSeen(Date.now());
  try {
    localStorage.setItem(SEEN, String(seen()));
  } catch {
    // storage denied: the dot comes back on the next load
  }
}
export function closeActivity(): void {
  setOpen(false);
}
export const toggleActivity = (): void => (open() ? closeActivity() : openActivity());

/**
 * The one way an action of the person goes through: a line « Saving… », then « Saved » or « Refused » (the reason,
 * a fix, « Retry »); the new value is on screen at once and the old one comes back on a refusal. Never moves the page.
 * A refusal or an action that can be undone shows a toast; an expected success stays silent, in the history only.
 * Resolves true when the action was taken.
 */
export function act(spec: ActSpec): Promise<boolean> {
  const id = ++seq;
  specs.set(id, spec);
  const held = (spec.holdMs ?? 0) > 0;
  setList((l) =>
    [
      {
        id,
        label: spec.label,
        state: (held ? "done" : "running") as ActState,
        at: Date.now(),
        undoable: held,
        target: spec.target,
      },
      ...l,
    ].slice(0, KEEP_LIVE),
  );
  setSpoken(id);
  tick(spec.target, held ? "done" : "running");
  const revert = spec.apply?.();
  return new Promise<boolean>((resolve) => {
    const send = async (): Promise<void> => {
      patch(id, { undoable: false });
      cancels.delete(id);
      let reason: string | undefined;
      try {
        const out = await spec.run();
        if (typeof out === "string" && out) reason = out;
        else if (out === false) reason = t("act.refused_default");
      } catch (e) {
        reason = e instanceof Error && e.message ? e.message : t("act.refused_default");
      }
      if (reason !== undefined) {
        revert?.();
        patch(id, { state: "refused", reason, fix: spec.fix });
        tick(spec.target, "refused");
        remember(id);
        toast(`${spec.label} : ${reason}`, { error: true, retry: () => retry(id) });
        resolve(false);
        return;
      }
      patch(id, { state: "done", undoable: spec.undo !== undefined });
      tick(spec.target, "done");
      if (spec.undo) {
        toast(spec.label, { undo: () => undo(id), ms: spec.undoMs ?? UNDO_MS });
        cancels.set(id, () => {
          clearTimeout(timers.get(id));
          revert?.();
          patch(id, { state: "undone", undoable: false });
          tick(spec.target, null);
          remember(id);
          void Promise.resolve()
            .then(spec.undo)
            .catch(() => undefined);
        });
        later(id, spec.undoMs ?? UNDO_MS, () => {
          cancels.delete(id);
          patch(id, { undoable: false });
          remember(id);
        });
      } else remember(id);
      resolve(true);
    };
    const start = () => {
      const prior = spec.key ? chains.get(spec.key) : undefined;
      const run = (prior ?? Promise.resolve()).then(send);
      if (spec.key) chains.set(spec.key, run);
    };
    if (held) {
      toast(spec.label, { undo: () => undo(id), ms: spec.holdMs });
      cancels.set(id, () => {
        clearTimeout(timers.get(id));
        waiting.delete(id);
        revert?.();
        patch(id, { state: "undone", undoable: false });
        tick(spec.target, null);
        remember(id);
        resolve(false);
      });
      waiting.set(id, start);
      later(id, spec.holdMs ?? 0, () => {
        waiting.delete(id);
        start();
      });
    } else start();
  });
}

/** An action already taken and told by its own toast, kept in the bell with the button that reverses it (« Redo »)
 * longer than the toast. Returns the id of its line. */
export function keep(label: string, fix: { label: string; run: () => void }): number {
  const id = ++seq;
  setList((l) =>
    [{ id, label, state: "done" as const, at: Date.now(), undoable: false, fix }, ...l].slice(0, KEEP_LIVE),
  );
  remember(id);
  return id;
}

/** "Undo" on a line: cancels a held action, or sends the inverse of a taken one. */
export function undo(id: number): void {
  cancels.get(id)?.();
  cancels.delete(id);
}

/** "Retry" on a refused line: the same action again, as a new line. */
export function retry(id: number): void {
  const spec = specs.get(id);
  dismiss(id);
  if (spec) void act(spec);
}

export function dismiss(id: number): void {
  specs.delete(id);
  setList((l) => l.filter((a) => a.id !== id));
}

/** Sends a request of the daemon without its own toast: the reason of a refusal, or null when taken. */
export async function post(url: string, init?: RequestInit): Promise<string | null> {
  try {
    const res = await http(url, init, { background: true });
    if (res.ok) return null;
    return (await res.text().catch(() => "")).trim() || t("toast.failed", { status: String(res.status) });
  } catch {
    return t("toast.unreachable");
  }
}

/** Forgets everything: for the tests. */
export function resetActivity(): void {
  for (const timer of timers.values()) clearTimeout(timer);
  timers.clear();
  cancels.clear();
  chains.clear();
  specs.clear();
  setList([]);
  setSpoken(null);
  setTicks({});
  setSaved([]);
  setDecided([]);
  decidedKnown = null;
  setOpen(false);
  setSeen(0);
}

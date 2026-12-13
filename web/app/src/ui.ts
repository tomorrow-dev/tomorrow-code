import { createSignal, onCleanup, onMount } from "solid-js";

export interface ToastItem {
  message: string;
  /** Present only when the action can be undone: the toast then shows "Undo". */
  undo?: () => void;
  /** The word of the undo button, "Undo" when absent. */
  undoLabel?: string;
  ms: number;
  /** A failure: shown in the color of errors. */
  error?: boolean;
  /** Present when the failed action can be tried again: the toast then shows "Retry". */
  retry?: () => void;
  /** How many times in a row the same message came: shown as ×N past 1. */
  count: number;
}

export interface ToastOptions {
  /** Called when the user clicks "Undo"; the commit is then skipped. */
  undo?: () => void;
  /** The word of the undo button: "Redo" when the action was itself an undo. */
  undoLabel?: string;
  /** Called when the delay is over without undo (or when a newer toast replaces this one). */
  commit?: () => void;
  ms?: number;
  error?: boolean;
  retry?: () => void;
}

const narrow = typeof matchMedia === "function" ? matchMedia("(max-width: 640px)") : null;
const [phone, setPhone] = createSignal(narrow?.matches ?? false);
narrow?.addEventListener("change", (e) => setPhone(e.matches));

/** The screen of a phone (640 px wide at most): the rail gives way to the top bar and the tabs. */
export { phone };

const DEFAULT_MS = 4000;
const [current, setCurrent] = createSignal<ToastItem | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;
let flush: (() => void) | undefined;

/**
 * One toast at a time, bottom left; the same message again counts up instead of stacking. Reversible actions leave
 * at once and are really sent after the delay (spec 6.2).
 */
export function toast(message: string, opts: ToastOptions = {}): void {
  clearTimeout(timer);
  flush?.();
  const ms = opts.ms ?? DEFAULT_MS;
  const prev = current();
  flush = opts.commit;
  setCurrent({
    message,
    ms,
    count: prev?.message === message ? prev.count + 1 : 1,
    error: opts.error,
    undoLabel: opts.undoLabel,
    retry: opts.retry
      ? () => {
          clearTimeout(timer);
          setCurrent(null);
          opts.retry?.();
        }
      : undefined,
    undo: opts.undo
      ? () => {
          clearTimeout(timer);
          flush = undefined;
          setCurrent(null);
          opts.undo?.();
        }
      : undefined,
  });
  timer = setTimeout(() => {
    flush?.();
    flush = undefined;
    setCurrent(null);
  }, ms);
}

export { current as toastNow };

export const [paletteOpen, setPaletteOpen] = createSignal(false);
export const [moreOpen, setMoreOpen] = createSignal(false);
export const [keysOpen, setKeysOpen] = createSignal(false);
/** The commands and skills of the session on screen, for the palette; empty elsewhere. */
export const [sessionCommands, setSessionCommands] = createSignal<{ name: string; summary: string }[]>([]);
/** Text the palette puts in the input of the session on screen (`/command `). */
export const [composerInsert, setComposerInsert] = createSignal<string | null>(null);
export const [contextOpen, setContextOpen] = createSignal(false);
export const [newProjectOpen, setNewProjectOpen] = createSignal(false);

/** A question of the app in its own modal: a text to type, or one of `choices` to pick. */
export interface AskRequest {
  title: string;
  value: string;
  choices: string[];
  answer: (value: string | null) => void;
}
export const [asking, setAsking] = createSignal<AskRequest | null>(null);

/** Asks `title` in the modal of the app; `null` when the person cancels. */
export function ask(
  title: string,
  opts: { value?: string; choices?: string[] } = {},
): Promise<string | null> {
  asking()?.answer(null);
  return new Promise((resolve) =>
    setAsking({
      title,
      value: opts.value ?? "",
      choices: opts.choices ?? [],
      answer: (value) => {
        setAsking(null);
        resolve(value);
      },
    }),
  );
}

type Listeners = Pick<Document, "addEventListener" | "removeEventListener">;

/**
 * Closes a popover on Escape or on a press outside `root`, and does nothing else: only a press on
 * one of its options picks. Escape stops there, so the composer does not take it to interrupt.
 */
export function dismissable(
  root: () => Element | undefined,
  open: () => boolean,
  close: () => void,
  doc: Listeners = document,
): void {
  const key = (e: KeyboardEvent) => {
    if (!open() || e.key !== "Escape") return;
    e.stopPropagation();
    close();
  };
  const down = (e: MouseEvent) => {
    if (open() && !root()?.contains(e.target as Node)) close();
  };
  onMount(() => {
    doc.addEventListener("keydown", key, true);
    doc.addEventListener("mousedown", down);
  });
  onCleanup(() => {
    doc.removeEventListener("keydown", key, true);
    doc.removeEventListener("mousedown", down);
  });
}

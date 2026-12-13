import { createEffect, createMemo, createRoot, createSignal, on } from "solid-js";
import { createStore, produce, reconcile, unwrap } from "solid-js/store";
import type { DetailChange } from "../../gen/DetailChange";
import type { DetailDelta } from "../../gen/DetailDelta";
import type { SessionDetail } from "../../gen/SessionDetail";
import { say, t } from "../../i18n";
import { http } from "../../net";
import { applyDetailDelta } from "../../sessionState";
import { createSharedStream } from "../../sharedStream";
import { toast } from "../../ui";
import { readable } from "./md";
import { createStreamWatch } from "./streamWatch";

const HIDDEN_CUTOFF_MS = 30_000;

/** The folders of the session in view (its worktree, its project, the home): the paths it shows start from them. */
const [roots, setRoots] = createSignal<string[]>([]);
/** The titles of the items of the session's project, by id: an id an agent writes alone reads as its title. */
const [titles, setTitles] = createSignal<ReadonlyMap<string, string>>(new Map());

export { setRoots, setTitles };

/** `text` as the person reads it in the session in view. */
export const shortPaths = (text: string): string => readable(text, roots(), titles());

/** A model asked from the page and not confirmed yet: the session, and the model it had. */
let asked: { session: string; from: string } | null = null;

/** Says « {model} au prochain tour » once the terminal took the model, not when it is asked. */
export function awaitModel(session: string, from: string): void {
  asked = { session, from };
}

const refused = (text: string) => text.startsWith("daemon.model_refused_");

/** What a new change says by itself: the model taken, a refusal, a notice with no turn. */
function announce(session: string, c: DetailChange): void {
  if (c.op === "notice") {
    if (refused(c.text)) asked = null;
    toast(say(c.text), { error: c.level !== "info" });
  } else if (c.op === "block_set" && c.block.block === "notice" && refused(c.block.text)) {
    asked = null;
  } else if (c.op === "head_set" && asked?.session === session && c.head.model !== asked.from) {
    asked = null;
    toast(t("session.t.model", { model: c.head.model }));
  }
}

export type DetailLoad = "loading" | "ready" | "missing" | "error";

/** A stream cut this long is opened again from a new snapshot: the browser waits 3 s between its own tries. */
const REVIVE_MS = 4000;

/** The last version of each session seen in this tab: what the page shows while tmrw cannot be reached. */
const known = new Map<string, SessionDetail>();

/**
 * One session: its snapshot, then its numbered deltas, in a stream shared by the tabs open on it; the stream is cut
 * after 30 s on a hidden tab.
 */
export function createSessionDetail(param: () => string) {
  return createRoot((dispose) => {
    // The URL changes for other reasons (project, filters): only another session loads again.
    const id = createMemo(param);
    const [detail, setDetail] = createStore<{ value: SessionDetail | null }>({ value: null });
    const [load, setLoad] = createSignal<DetailLoad>("loading");
    const [connected, setConnected] = createSignal(false);
    const [buffered, setBuffered] = createSignal(false);
    const watch = createStreamWatch();
    // For the browser console: `tmrwStream()` says when the pieces of the last answers arrived and were painted.
    (window as unknown as { tmrwStream?: () => unknown }).tmrwStream = () => watch.stats();
    let stream: ReturnType<typeof createSharedStream> | undefined;
    let hiddenTimer: ReturnType<typeof setTimeout> | undefined;
    let current = "";
    let revive: ReturnType<typeof setTimeout> | undefined;
    /** The next opening takes the lock from the tab that leads. */
    let steal = false;

    const remember = () => {
      if (detail.value) known.set(detail.value.head.id, unwrap(detail.value));
    };
    const close = () => {
      clearTimeout(revive);
      stream?.close();
      stream = undefined;
      setConnected(false);
    };

    async function start(): Promise<void> {
      const target = id();
      current = target;
      try {
        const res = await http(`/api/session?id=${encodeURIComponent(target)}`, undefined, { expect: [404] });
        if (target !== current) return;
        if (res.status === 404) {
          setLoad("missing");
          return;
        }
        if (!res.ok) throw new Error(String(res.status));
        const snapshot: SessionDetail = await res.json();
        if (detail.value && detail.value.head.id === target) setDetail("value", reconcile(snapshot));
        else setDetail("value", snapshot);
        setLoad("ready");
        listen(target);
      } catch {
        setLoad("error");
        setConnected(false);
      }
    }

    /** The deltas after the `seq` of the page; the daemon sends `resync` when it no longer holds them. */
    function listen(target: string): void {
      stream ??= createSharedStream(`tmrw.session.${target}`, {
        url: () => `/api/session/events?id=${encodeURIComponent(target)}&since=${detail.value?.seq ?? 0}`,
        live: (on) => {
          if (on) watch.reset();
          setConnected(on);
          if (on) clearTimeout(revive);
          else cutSoon();
        },
        resync: () => void start(),
        // Refused (a 404 while the session starts, a proxy's 502): the browser gives up, the page starts over.
        closed: () => cutSoon(),
        message: (data) => {
          const delta: DetailDelta = JSON.parse(data);
          const c = delta.change;
          if (c.op === "block_append" || (c.op === "block_set" && c.block.block === "text")) {
            if (watch.text()) setBuffered(true);
          }
          if (delta.seq > (detail.value?.seq ?? Number.POSITIVE_INFINITY)) announce(target, delta.change);
          let ok = true;
          setDetail(
            produce((draft) => {
              if (draft.value) ok = applyDetailDelta(draft.value, delta);
            }),
          );
          if (!ok) void start();
        },
      });
      stream.open(steal);
      steal = false;
    }

    /**
     * A stream that stays cut takes a new snapshot and opens again, this tab leading: the events missed
     * meanwhile (a message sent, the answer) show without reloading the page.
     */
    function cutSoon(): void {
      clearTimeout(revive);
      revive = setTimeout(() => {
        if (connected() || document.hidden || !stream) return;
        steal = true;
        void start();
      }, REVIVE_MS);
    }

    createEffect(
      on(id, () => {
        // A short id that resolves to the session already shown: nothing to load again, the page keeps its place.
        if (detail.value?.head.id === id()) return;
        close();
        remember();
        setDetail("value", known.get(id()) ?? null);
        setLoad("loading");
        void start();
      }),
    );

    const onVisibility = () => {
      if (document.hidden) hiddenTimer = setTimeout(close, HIDDEN_CUTOFF_MS);
      else {
        clearTimeout(hiddenTimer);
        // Back on the tab: the stream resumes where the page stands, a snapshot only if deltas were lost.
        const d = detail.value;
        if (stream) return;
        if (d && d.head.id === id() && load() === "ready") listen(id());
        else void start();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    // A tab opened in the background is hidden from the start.
    if (document.hidden) hiddenTimer = setTimeout(close, HIDDEN_CUTOFF_MS);

    return {
      detail: () => detail.value,
      load,
      connected,
      /** The pieces of an answer came in bursts after silences: a proxy holds the stream back. */
      buffered,
      retry: () => {
        steal = true;
        void start();
      },
      dispose: () => {
        remember();
        document.removeEventListener("visibilitychange", onVisibility);
        close();
        dispose();
      },
    };
  });
}

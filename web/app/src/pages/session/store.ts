import { createEffect, createMemo, createRoot, createSignal, on } from "solid-js";
import { createStore, produce, reconcile } from "solid-js/store";
import type { DetailDelta } from "../../gen/DetailDelta";
import type { SessionDetail } from "../../gen/SessionDetail";
import { http } from "../../net";
import { applyDetailDelta } from "../../sessionState";

const HIDDEN_CUTOFF_MS = 30_000;

export type DetailLoad = "loading" | "ready" | "missing" | "error";

/** One session: its snapshot, then its numbered deltas; the stream is cut after 30 s on a hidden tab. */
export function createSessionDetail(param: () => string) {
  return createRoot((dispose) => {
    // The URL changes for other reasons (project, filters): only another session loads again.
    const id = createMemo(param);
    const [detail, setDetail] = createStore<{ value: SessionDetail | null }>({ value: null });
    const [load, setLoad] = createSignal<DetailLoad>("loading");
    const [connected, setConnected] = createSignal(false);
    let source: EventSource | undefined;
    let hiddenTimer: ReturnType<typeof setTimeout> | undefined;
    let current = "";

    const close = () => {
      source?.close();
      source = undefined;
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
        listen(target, snapshot.seq);
      } catch {
        setLoad("error");
        setConnected(false);
      }
    }

    /** The deltas after `since`; the daemon sends `resync` when it no longer holds them. */
    function listen(target: string, since: number): void {
      close();
      source = new EventSource(`/api/session/events?id=${encodeURIComponent(target)}&since=${since}`);
      source.onopen = () => setConnected(true);
      source.onerror = () => setConnected(false);
      source.addEventListener("resync", () => void start());
      source.onmessage = (e) => {
        const delta: DetailDelta = JSON.parse(e.data);
        let ok = true;
        setDetail(
          produce((draft) => {
            if (draft.value) ok = applyDetailDelta(draft.value, delta);
          }),
        );
        if (!ok) void start();
      };
    }

    createEffect(
      on(id, () => {
        close();
        setDetail("value", null);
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
        if (source) return;
        if (d && d.head.id === id() && load() === "ready") listen(id(), d.seq);
        else void start();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);

    return {
      detail: () => detail.value,
      load,
      connected,
      retry: () => void start(),
      dispose: () => {
        document.removeEventListener("visibilitychange", onVisibility);
        close();
        dispose();
      },
    };
  });
}

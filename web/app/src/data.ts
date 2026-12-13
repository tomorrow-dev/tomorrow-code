import { batch, createMemo, createRoot, createSignal } from "solid-js";
import { createStore, produce, reconcile } from "solid-js/store";
import { nameProjectsFrom } from "./format";
import type { Command } from "./gen/Command";
import type { Decision } from "./gen/Decision";
import type { Delta } from "./gen/Delta";
import type { Reply } from "./gen/Reply";
import type { Snapshot } from "./gen/Snapshot";
import { adoptLanguage, say, t } from "./i18n";
import { http } from "./net";
import { bumpBacklog } from "./pages/backlog/backlog";
import { param } from "./router";
import { createSharedStream } from "./sharedStream";
import { applyDelta } from "./state";
import { toast } from "./ui";

const HIDDEN_CUTOFF_MS = 30_000;

const empty = (): Snapshot => ({
  seq: 0,
  hosts: [],
  projects: [],
  decisions: [],
  sessions: [],
  objectives: [],
  accounts: [],
  feed: [],
  delivered: [],
  periods: [],
  capacity: [],
  routines: [],
  settings: { autopilot: true, auto_switch: true, quiet_hours: null },
  language: "",
  offer: false,
});

export const [state, setState] = createStore<Snapshot>(empty());

/** A decision that waits for an answer: a notice only informs, it never counts among what waits for you. */
nameProjectsFrom((id) => state.projects.find((p) => p.id === id)?.name);

export const asksYou = (d: Decision): boolean => d.detail.kind !== "notice";

export type Load = "loading" | "ready" | "error";
const [load, setLoad] = createSignal<Load>("loading");
/** False once the stream broke or the daemon did not answer: not before it opened, nor while a hidden tab has it cut. */
const [connected, setConnected] = createSignal(true);
/** False while the device has no network: a stream may stay open on a dead link long after it. */
const [network, setNetwork] = createSignal(navigator.onLine !== false);
addEventListener("online", () => setNetwork(true));
addEventListener("offline", () => setNetwork(false));

/** Simulated state (`?state=`, formerly `?etat=`), for design review without a daemon in that state. */
export const STATES = ["loading", "empty", "error", "offline", "load"] as const;
export type Simulated = (typeof STATES)[number];
export const simulated = (): Simulated | null => {
  const s = param("state");
  return STATES.includes(s as Simulated) ? (s as Simulated) : null;
};

const derived = createRoot(() => ({
  loadState: createMemo<Load>(() => {
    const s = simulated();
    if (s === "loading") return "loading";
    if (s === "error") return "error";
    return load();
  }),
  online: createMemo(() => (simulated() === "offline" ? false : connected() && network())),
  isEmpty: createMemo(() => simulated() === "empty" || (load() === "ready" && state.projects.length === 0)),
  waiting: createMemo(() => state.decisions.filter(asksYou).length),
  working: createMemo(() => state.sessions.filter((s) => s.state === "working").length),
}));

export const { loadState, online, isEmpty, waiting, working } = derived;

const STREAM_RETRY_MS = 2000;
let hiddenTimer: ReturnType<typeof setTimeout> | undefined;

async function resync(): Promise<void> {
  try {
    const res = await http("/api/snapshot", undefined, { background: true });
    if (res.status === 401) {
      document.body.textContent = t("pair.unpaired");
      throw new Error("unpaired");
    }
    if (!res.ok) throw new Error(String(res.status));
    const snapshot: Snapshot = await res.json();
    const resumed = state.seq !== 0;
    batch(() => {
      if (state.seq === 0) setState(snapshot);
      else setState(reconcile(snapshot, { key: "id" }));
      setLoad("ready");
    });
    // A new snapshot after a cut may have skipped backlog deltas: the ticket pages read again.
    if (resumed) bumpBacklog();
    void adoptLanguage(snapshot.language);
  } catch {
    setLoad("error");
    throw new Error("snapshot");
  }
}

function receive(data: string): void {
  const delta: Delta = JSON.parse(data);
  let ok = true;
  setState(
    produce((draft) => {
      ok = applyDelta(draft, delta);
    }),
  );
  if (!ok) void start();
  else if (delta.change.op === "skills_changed") told(delta.change.added, delta.change.removed);
  else if (delta.change.op === "sandbox_changed") setSandboxSeen(sandboxSeen() + 1);
  else if (delta.change.op === "backlog_changed") bumpBacklog();
}

const CONFIRM_MS = 3000;
let confirming: ReturnType<typeof setTimeout> | undefined;

/**
 * A stream that breaks is not yet a cut network: the browser drops it when a page opens many reads at once, and opens
 * it again by itself. It reads as offline only when, a moment later, it is still broken and the daemon does not
 * answer a plain request either; while the daemon answers, it looks again.
 */
function streamLive(on: boolean): void {
  clearTimeout(confirming);
  confirming = undefined;
  if (on) return void setConnected(true);
  const check = () => {
    confirming = setTimeout(() => {
      http("/api/v1/health", { cache: "no-store" }, { background: true }).then(
        () => confirming && check(),
        () => confirming && setConnected(false),
      );
    }, CONFIRM_MS);
  };
  check();
}

/** One stream for every tab of the origin, opened by one of them. */
const events = createSharedStream("tmrw.events", {
  url: () => `/api/events?since=${state.seq}`,
  live: streamLive,
  // A stream refused (the daemon restarts, 503) is closed for good: start over from a snapshot.
  closed: () => setTimeout(() => void start(), STREAM_RETRY_MS),
  // The daemon no longer holds our `seq`: start over from a snapshot.
  resync: () => void start(),
  message: receive,
});

/** Bumped each time a session tells a new sandbox mode: the System page reads the sandbox again. */
export const [sandboxSeen, setSandboxSeen] = createSignal(0);

/** Bumped each time the skills change on disk: the pages that list them read them again. */
export const [skillsSeen, setSkillsSeen] = createSignal(0);

function told(added: string[], removed: string[]): void {
  const lines = [
    added.length ? say(`daemon.skills_added\u001f${added.join(", ")}`) : "",
    removed.length ? say(`daemon.skills_removed\u001f${removed.join(", ")}`) : "",
  ];
  toast(lines.filter(Boolean).join(" · "));
  setSkillsSeen(skillsSeen() + 1);
}

export async function start(): Promise<void> {
  try {
    await resync();
    events.open();
  } catch {
    clearTimeout(confirming);
    confirming = undefined;
    setConnected(false);
  }
}

export function stop(): void {
  events.close();
}

/** A hidden tab cuts its stream after 30 s and comes back by snapshot, to spare battery and daemon. */
export function watchVisibility(): void {
  // A tab opened in the background is hidden from the start.
  if (document.hidden) hiddenTimer = setTimeout(stop, HIDDEN_CUTOFF_MS);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) hiddenTimer = setTimeout(stop, HIDDEN_CUTOFF_MS);
    else {
      clearTimeout(hiddenTimer);
      if (!events.active()) void start();
    }
  });
}

const post = (command: Command): RequestInit => ({
  method: "POST",
  headers: { "content-type": "application/json" },
  body: JSON.stringify(command),
});

/** Sends an intent and returns the daemon's reply; null when the daemon did not answer (said in a toast). */
export async function ask(command: Command): Promise<Reply | null> {
  try {
    const res = await http("/api/commands", post(command));
    return res.ok ? ((await res.json()) as Reply) : null;
  } catch {
    return null;
  }
}

/** Sends an intent and returns the reason of a refusal (null when taken), without a toast: the activity line says it. */
export async function refusalQuiet(command: Command): Promise<string | null> {
  try {
    const res = await http("/api/commands", post(command), { background: true });
    if (res.ok) return null;
    return (await res.text().catch(() => "")).trim() || t("toast.failed", { status: String(res.status) });
  } catch {
    return t("toast.unreachable");
  }
}

/** Sends intents one after the other, quietly: the reason of the first refusal, null when all were taken. */
export async function refusalAll(commands: Command[]): Promise<string | null> {
  for (const command of commands) {
    const reason = await refusalQuiet(command);
    if (reason !== null) return reason;
  }
  return null;
}

/** Sends an intent; a refusal shows the daemon's reason in an error toast, wherever it was sent from. */
export async function send(command: Command): Promise<boolean> {
  return (await refusal(command)) === null;
}

/** Sends an intent: `null` when the daemon took it, else its reason, also shown in an error toast. */
export async function refusal(command: Command): Promise<string | null> {
  try {
    const res = await http("/api/commands", post(command), { retry: () => void send(command) });
    if (res.ok) return null;
    return (await res.text().catch(() => "")).trim() || t("toast.failed", { status: String(res.status) });
  } catch {
    return t("toast.unreachable");
  }
}

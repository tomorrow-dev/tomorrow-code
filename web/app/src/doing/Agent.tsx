import { createSignal, onCleanup, Show } from "solid-js";
import { state } from "../data";
import { nowSecs } from "../format";
import type { Session } from "../gen/Session";
import type { SessionHead } from "../gen/SessionHead";
import { t } from "../i18n";
import { href } from "../router";
import { isWorking, live, type Phase, phaseOf } from "./rules";
import "./doing.css";

/** One shared second: every line that shows a live duration reads it, one timer runs while any is on screen. */
const [tick, setTick] = createSignal(nowSecs());
let users = 0;
let timer: ReturnType<typeof setInterval> | undefined;

/** The current second, kept up to date while the caller lives. */
export function useNow(): () => number {
  if (users++ === 0) {
    setTick(nowSecs());
    timer = setInterval(() => setTick(nowSecs()), 1000);
  }
  onCleanup(() => {
    if (--users === 0) clearInterval(timer);
  });
  return tick;
}

/** What the session does, in the third person (« il lit le projet »). */
export const what = (s: Session, now: number): string => t(`doing.he.${phaseOf(s, now)}` as const);

/** What the session says of itself (« Je lis le projet… »). */
export const myself = (phase: Phase): string => t(`doing.me.${phase}` as const);

/** « Agent au travail depuis 2 min — il lit le projet », a line that opens the session of the agent. */
export function AgentLine(props: { s: Session }) {
  const now = useNow();
  return (
    <a class="agent-line" href={href(`/session?s=${props.s.id}`)} data-session={props.s.id}>
      <span class="st run" />
      <span class="agent-tx">
        {t("doing.line", {
          since: t("doing.since", { d: live(now() - props.s.started_at) }),
          what: what(props.s, now()),
        })}
      </span>
    </a>
  );
}

/** « 2 agents au travail », at the head of the home; opens the list of the sessions. */
export function AgentCount(props: { sessions: Session[] }) {
  const n = () => props.sessions.filter(isWorking).length;
  return (
    <Show when={n() > 0}>
      <a class="agent-count" href={href("/sessions")} title={t("doing.count_title")}>
        <span class="st run" />
        <b>{t("doing.count", { n: n() })}</b>
      </a>
    </Show>
  );
}

/** The row of the session of a head, for what only the list of sessions tells (its last call). */
const rowOf = (head: SessionHead): Session | undefined => state.sessions.find((s) => s.id === head.id);

/** The phase a session tells of itself, from its head and its row. */
const phaseOfHead = (head: SessionHead, now: number): Phase => {
  const row = rowOf(head);
  return phaseOf({ state: head.state, started_at: row?.started_at ?? now, doing: row?.doing }, now);
};

/** « Je lis le projet… · 2 min · $0.12 »: what a working session does, how long and for how much, live. */
export function LiveMeter(props: { head: SessionHead }) {
  const now = useNow();
  return (
    <Show when={props.head.state === "working"}>
      <span class="s-live" role="status">
        <span class="st run" />
        <span class="s-live-tx">{myself(phaseOfHead(props.head, now()))}</span>
        <span class="num">{live(now() - (rowOf(props.head)?.started_at ?? now()))}</span>
        <span class="num">{props.head.cost}</span>
      </span>
    </Show>
  );
}

/** A session with nothing said yet is never an empty screen: it says what it does at once. */
export function Starting(props: { head: SessionHead }) {
  const now = useNow();
  return (
    <div class="s-start" role="status">
      <span class="st run" />
      <b>{myself(phaseOfHead(props.head, now()))}</b>
      <span class="muted">
        {t("doing.duration")} {live(now() - (rowOf(props.head)?.started_at ?? now()))} · {t("doing.cost")}{" "}
        {props.head.cost}
      </span>
    </div>
  );
}

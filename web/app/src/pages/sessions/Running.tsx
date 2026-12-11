import { createEffect, createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import { send, state } from "../../data";
import { sessionTitle } from "../../doing/rules";
import { duration, nowSecs, projectName } from "../../format";
import type { BackgroundTask } from "../../gen/BackgroundTask";
import type { Session } from "../../gen/Session";
import { t } from "../../i18n";
import { http } from "../../net";
import { href } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import "./sessions.css";

/** The end of the output of a command, read again every two seconds while it is open and runs. */
function Journal(props: { session: string; task: BackgroundTask }) {
  const [text, setText] = createSignal("");
  let pre: HTMLPreElement | undefined;
  const read = async () => {
    const res = await http(
      `/api/session/task?id=${encodeURIComponent(props.session)}&task=${encodeURIComponent(props.task.id)}`,
      undefined,
      { expect: [404] },
    );
    if (!res.ok) return;
    setText(await res.text());
    queueMicrotask(() => pre?.scrollTo({ top: pre.scrollHeight }));
  };
  void read();
  const timer = setInterval(() => {
    if (props.task.ended_at === null) void read();
  }, 2000);
  onCleanup(() => clearInterval(timer));
  createEffect(() => {
    if (props.task.ended_at !== null) void read();
  });
  return (
    <pre
      ref={pre}
      class="muted mono"
      style="white-space:pre-wrap;font-size:var(--fs-xs);max-height:16rem;overflow:auto;margin:0 0 8px"
    >
      {text() || t("session.tasks_running")}
    </pre>
  );
}

function Task(props: { session: Session; task: BackgroundTask; now: number }) {
  const [open, setOpen] = createSignal(false);
  const live = () => props.task.kind === "command" && !!props.task.output;
  const stop = () => {
    void send({
      cmd: "session",
      session: props.session.id,
      command: { type: "agent_stop", id: props.task.id },
    });
    toast(t("sessions.run_stopped", { name: props.task.label || props.task.name }));
  };
  return (
    <>
      <div class="ses run-row">
        <Icon name={props.task.kind === "command" ? "terminal" : "bot"} />
        <span class="tx">
          <b>{props.task.label || props.task.name}</b>{" "}
          <span class="dim mono">
            {props.task.kind === "command" ? props.task.name : (props.task.doing ?? props.task.name)}
          </span>
        </span>
        <span class="dim num">{duration(Math.max(0, props.now - props.task.started_at))}</span>
        <span class="acts">
          <Show
            when={live()}
            fallback={
              <a class="btn ghost" href={href(`/session?s=${props.session.id}`)}>
                {t("sessions.run_logs")}
              </a>
            }
          >
            <button class="btn ghost" type="button" aria-expanded={open()} onClick={() => setOpen(!open())}>
              {t("sessions.run_logs")}
            </button>
          </Show>
          <button class="btn ghost" type="button" onClick={stop}>
            <Icon name="stop" />
            {t("sessions.run_stop")}
          </button>
        </span>
      </div>
      <Show when={open()}>
        <Journal session={props.session.id} task={props.task} />
      </Show>
    </>
  );
}

/** What runs now, across the sessions: the sessions at work and their background tasks, each with its logs and Stop. */
export default function Running() {
  const [now, setNow] = createSignal(nowSecs());
  const timer = setInterval(() => setNow(nowSecs()), 1000);
  onCleanup(() => clearInterval(timer));
  const active = createMemo(() =>
    state.sessions.filter((s) => s.state === "working" || s.running.length > 0),
  );
  const interrupt = (s: Session) => {
    void send({
      cmd: "session",
      session: s.id,
      command: { type: "interrupt" },
    });
    toast(
      t("sessions.run_interrupted", {
        name: sessionTitle(s, [], t("doing.untitled")),
      }),
    );
  };
  return (
    <main class="page pg-sessions">
      <header class="page-head">
        <div>
          <h1>{t("nav.running")}</h1>
        </div>
      </header>
      <Show when={active().length > 0} fallback={<p class="muted">{t("sessions.run_none")}</p>}>
        <For each={active()}>
          {(s) => (
            <section>
              <div class="ses run-row">
                <span class={`st ${s.state === "working" ? "run" : "idle"}`} />
                <span class="tx">
                  <b>{sessionTitle(s, [], t("doing.untitled"))}</b>{" "}
                  <span class="dim">{projectName(s.project)}</span>
                </span>
                <span class="dim num">{duration(Math.max(0, now() - s.started_at))}</span>
                <span class="acts">
                  <a class="btn ghost" href={href(`/session?s=${s.id}`)}>
                    {t("sessions.run_logs")}
                  </a>
                  <Show when={s.state === "working"}>
                    <button class="btn ghost" type="button" onClick={() => interrupt(s)}>
                      <Icon name="stop" />
                      {t("sessions.run_stop")}
                    </button>
                  </Show>
                </span>
              </div>
              <For each={s.running}>{(task) => <Task session={s} task={task} now={now()} />}</For>
            </section>
          )}
        </For>
      </Show>
    </main>
  );
}

import { createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import { send, state } from "../../data";
import { duration, nowSecs, projectName } from "../../format";
import type { BackgroundTask } from "../../gen/BackgroundTask";
import type { Session } from "../../gen/Session";
import { t } from "../../i18n";
import { href } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import "./sessions.css";

function Task(props: { session: Session; task: BackgroundTask; now: number }) {
  const stop = () => {
    void send({
      cmd: "session",
      session: props.session.id,
      command: { type: "agent_stop", id: props.task.id },
    });
    toast(t("sessions.run_stopped", { name: props.task.label || props.task.name }));
  };
  return (
    <div class="ses">
      <Icon name={props.task.kind === "command" ? "terminal" : "bot"} />
      <span class="tx">
        <b>{props.task.label || props.task.name}</b>{" "}
        <span class="dim mono">
          {props.task.kind === "command" ? props.task.name : (props.task.doing ?? props.task.name)}
        </span>
      </span>
      <span class="dim">{duration(Math.max(0, props.now - props.task.started_at))}</span>
      <a class="btn ghost" href={href(`/session?s=${props.session.id}`)}>
        {t("sessions.run_logs")}
      </a>
      <button class="btn ghost" type="button" onClick={stop}>
        <Icon name="stop" />
        {t("sessions.run_stop")}
      </button>
    </div>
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
    void send({ cmd: "session", session: s.id, command: { type: "interrupt" } });
    toast(t("sessions.run_interrupted", { name: s.title }));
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
              <div class="ses">
                <span class={`st ${s.state === "working" ? "run" : "idle"}`} />
                <span class="tx">
                  <b>{s.title}</b> <span class="dim">{projectName(s.project)}</span>
                </span>
                <span class="dim">{duration(Math.max(0, now() - s.started_at))}</span>
                <a class="btn ghost" href={href(`/session?s=${s.id}`)}>
                  {t("sessions.run_logs")}
                </a>
                <Show when={s.state === "working"}>
                  <button class="btn ghost" type="button" onClick={() => interrupt(s)}>
                    <Icon name="stop" />
                    {t("sessions.run_stop")}
                  </button>
                </Show>
              </div>
              <For each={s.running}>{(task) => <Task session={s} task={task} now={now()} />}</For>
            </section>
          )}
        </For>
      </Show>
    </main>
  );
}

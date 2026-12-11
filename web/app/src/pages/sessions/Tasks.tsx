import { createEffect, createSignal, For, onCleanup, Show } from "solid-js";
import { send } from "../../data";
import { fullDate, when } from "../../format";
import type { BackgroundTask } from "../../gen/BackgroundTask";
import type { Session } from "../../gen/Session";
import { t } from "../../i18n";
import { http } from "../../net";
import { href } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { Row } from "../../ui/Row";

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
    <pre ref={pre} class="ses-log">
      {text() || t("sessions.log_wait")}
    </pre>
  );
}

function Task(props: { session: Session; task: BackgroundTask }) {
  const [open, setOpen] = createSignal(false);
  const live = () => props.task.kind === "command" && !!props.task.output;
  const name = () => props.task.label || props.task.name;
  const what = () =>
    props.task.kind === "command" ? props.task.name : (props.task.doing ?? props.task.name);
  const stop = () => {
    void send({
      cmd: "session",
      session: props.session.id,
      command: { type: "agent_stop", id: props.task.id },
    });
    toast(t("sessions.run_stopped", { name: name() }));
  };
  return (
    <div class="ses-task">
      <Row
        title={name()}
        status={<Icon name={props.task.kind === "command" ? "terminal" : "bot"} />}
        project={
          <span class="mono" title={what()}>
            {what()}
          </span>
        }
        meta={<span title={fullDate(props.task.started_at)}>{when(props.task.started_at)}</span>}
        onOpen={live() ? () => setOpen(!open()) : undefined}
        href={live() ? undefined : href(`/session?s=${props.session.id}`)}
        actions={
          <>
            <Show when={live()}>
              <button
                class="btn sm ghost"
                type="button"
                aria-expanded={open()}
                onClick={() => setOpen(!open())}
              >
                {t("sessions.run_logs")}
              </button>
            </Show>
            <button class="btn sm ghost" type="button" onClick={stop}>
              <Icon name="stop" />
              {t("sessions.run_stop")}
            </button>
          </>
        }
      />
      <Show when={open()}>
        <Journal session={props.session.id} task={props.task} />
      </Show>
    </div>
  );
}

/** The background tasks of a session at work, under its line: each with its logs and Stop. */
export function Tasks(props: { session: Session }) {
  return <For each={props.session.running}>{(task) => <Task session={props.session} task={task} />}</For>;
}

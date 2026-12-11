import { createSignal, For, Show } from "solid-js";
import { send } from "../../data";
import { projectName } from "../../format";
import type { Project } from "../../gen/Project";
import type { TicketSource } from "../../gen/TicketSource";
import { t } from "../../i18n";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";

/** The trackers connected by a name and, but for a program, a token. */
const TRACKERS = ["github_projects", "linear", "jira", "command"] as const;
type Tracker = (typeof TRACKERS)[number];

/** A project without a source of tickets: it works with manual sessions, and offers to connect one (spec 3.3). */
export function NoSource(props: { project: Project }) {
  const [open, setOpen] = createSignal<Tracker | null>(null);
  const [target, setTarget] = createSignal("");
  const [token, setToken] = createSignal("");
  const connect = (source: TicketSource, message: string) => {
    void send({ cmd: "connect_source", project: props.project.id, source });
    toast(message);
  };
  const choose = (tracker: Tracker) => {
    setOpen(open() === tracker ? null : tracker);
    setTarget("");
    setToken("");
  };
  const submit = (tracker: Tracker) => {
    const name = target().trim();
    if (!name) return;
    const secret = token().trim();
    void send({
      cmd: "connect_source",
      project: props.project.id,
      source: tracker,
      target: name,
      ...(secret ? { token: secret } : {}),
    });
    toast(t("nosource.connected", { target: name }));
    setOpen(null);
  };
  return (
    <div class="card empty-big">
      <Icon name="inbox" />
      <b>{t("nosource.title", { project: projectName(props.project.id) })}</b>
      <p class="muted">{t("nosource.text")}</p>
      <div class="acts" style="display:flex;gap:8px;justify-content:center;flex-wrap:wrap;margin-top:12px">
        <Show when={props.project.backlog_file}>
          {(file) => (
            <button
              class="btn primary"
              type="button"
              onClick={() => connect("backlog_file", t("nosource.read_done", { file: file() }))}
            >
              {t("nosource.read", { file: file() })}
            </button>
          )}
        </Show>
        <Show when={!props.project.backlog_file}>
          <button
            class="btn primary"
            type="button"
            onClick={() => connect("backlog_file", t("nosource.create_done"))}
          >
            {t("nosource.create")}
          </button>
        </Show>
        <Show when={props.project.github}>
          <button
            class="btn"
            type="button"
            onClick={() => connect("github_issues", t("nosource.github_done"))}
          >
            {t("nosource.github")}
          </button>
        </Show>
        <For each={TRACKERS}>
          {(tracker) => (
            <button
              class="btn"
              type="button"
              aria-expanded={open() === tracker}
              onClick={() => choose(tracker)}
            >
              {t(`nosource.${tracker}`)}
            </button>
          )}
        </For>
      </div>
      <Show when={open()}>
        {(tracker) => (
          <form
            style="display:flex;gap:8px;justify-content:center;flex-wrap:wrap;margin-top:12px"
            onSubmit={(e) => {
              e.preventDefault();
              submit(tracker());
            }}
          >
            <input
              name="target"
              aria-label={t(`nosource.target.${tracker()}`)}
              placeholder={t(`nosource.target.${tracker()}`)}
              value={target()}
              onInput={(e) => setTarget(e.currentTarget.value)}
            />
            <Show when={tracker() !== "command"}>
              <input
                name="token"
                type="password"
                autocomplete="off"
                aria-label={t(tracker() === "jira" ? "nosource.token.jira" : "nosource.token")}
                placeholder={t(tracker() === "jira" ? "nosource.token.jira" : "nosource.token")}
                value={token()}
                onInput={(e) => setToken(e.currentTarget.value)}
              />
            </Show>
            <button class="btn primary" type="submit" disabled={!target().trim()}>
              {t("nosource.connect")}
            </button>
          </form>
        )}
      </Show>
    </div>
  );
}

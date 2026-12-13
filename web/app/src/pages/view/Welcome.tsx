import { For, type JSX, Show } from "solid-js";
import { send, state } from "../../data";
import type { Welcome as WelcomeData } from "../../gen/Welcome";
import { t } from "../../i18n";
import { http } from "../../net";
import { createResource } from "../../resource";
import { navigate } from "../../router";
import { Icon } from "../../shell/Icon";
import { setNewProjectOpen, toast } from "../../ui";

async function load(): Promise<WelcomeData | null> {
  const res = await http("/api/welcome");
  return res.ok ? ((await res.json()) as WelcomeData) : null;
}

function Step(props: { n: number; done: boolean; title: string; text: string; children?: JSX.Element }) {
  return (
    <div class={`ob-step ${props.done ? "done" : ""}`}>
      <span class="ob-n">{props.done ? <Icon name="check" /> : props.n}</span>
      <span>
        <b>{props.title}</b>
        <small>{props.text}</small>
      </span>
      {props.children}
    </div>
  );
}

/** First launch: one row to add a project; the first connection shows in one discreet line only when something is missing. */
export default function Welcome() {
  const [data] = createResource(load);
  const add = (name: string) => {
    const host = state.hosts.find((h) => h.online)?.id ?? state.hosts[0]?.id ?? "";
    void send({
      cmd: "add_project",
      host,
      project: { source: "open", path: `~/Workspace/${name}`, group: null },
    });
    toast(t("onb.added", { name }));
  };
  return (
    <Show when={data()}>
      {(w) => (
        <div class="onb card">
          <h2>{t("onb.title")}</h2>
          <Show when={!w().account}>
            <p class="muted">
              {t("onb.missing")}{" "}
              <button class="btn sm ghost" type="button" onClick={() => navigate("/capacity")}>
                {t("onb.s1_none")}
              </button>
            </p>
          </Show>
          <Step
            n={1}
            done={false}
            title={t("onb.s3")}
            text={
              w().found.length ? t("onb.s3d", { n: w().found.length, dir: "~/Workspace" }) : t("onb.s3d_none")
            }
          >
            <span class="ob-acts">
              <For each={w().found}>
                {(name) => (
                  <button class="btn sm" type="button" onClick={() => add(name)}>
                    <Icon name="plus" />
                    {name}
                  </button>
                )}
              </For>
              <button class="btn sm" type="button" onClick={() => setNewProjectOpen(true)}>
                {t("np.title")}
              </button>
            </span>
          </Step>
        </div>
      )}
    </Show>
  );
}

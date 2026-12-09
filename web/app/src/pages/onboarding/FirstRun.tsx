import { createEffect, createSignal, For, Match, onCleanup, Show, Switch } from "solid-js";
import { refusal } from "../../data";
import { projectName } from "../../format";
import type { AutonomyChoice } from "../../gen/AutonomyChoice";
import type { FirstRunAnswer } from "../../gen/FirstRunAnswer";
import type { FirstRunStage } from "../../gen/FirstRunStage";
import { t } from "../../i18n";
import { createResource } from "../../resource";
import { navigate, param, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { bumpBacklog, loadBacklog } from "../backlog/backlog";
import { listen } from "../view/assist";
import "./first-run.css";

const STEPS: FirstRunStage[] = ["goal", "kind", "autonomy"];
const SHOWN = 6;

const LEVELS: {
  level: AutonomyChoice;
  label: "first.auto_all" | "first.auto_deliveries" | "first.auto_pilot";
}[] = [
  { level: "validate_all", label: "first.auto_all" },
  { level: "validate_deliveries", label: "first.auto_deliveries" },
  { level: "autopilot", label: "first.auto_pilot" },
];

/** First launch of a project, in three steps; every step is skipped, and leaving halfway resumes at the same one. */
export default function FirstRun() {
  const [data, { refetch }] = createResource(() => ({ p: "", v: 0 }), loadBacklog, { initialValue: null });
  const [busy, setBusy] = createSignal(false);
  const [goal, setGoal] = createSignal("");
  const [heard, setHeard] = createSignal<number | null>(null);
  let stopListening: (() => void) | null = null;
  onCleanup(() => stopListening?.());

  const loaded = () => {
    const d = data();
    return d && d !== "error" ? d : null;
  };
  const pending = () => loaded()?.first_run ?? [];
  const [chosen, setChosen] = createSignal<string | null>(null);
  const [level, setLevel] = createSignal<AutonomyChoice>("validate_deliveries");
  // The project the page is about: the one picked here, else the one in scope; never another one by default.
  // With nothing in scope and one project waiting, that one.
  const at = () => {
    const wanted = chosen() ?? project();
    const list = pending();
    return list.find((f) => f.project === wanted) ?? (wanted || list.length !== 1 ? undefined : list[0]);
  };
  // A project just created reaches the list a moment later: it is read again a few times.
  let tries = 0;
  createEffect(() => {
    if (!loaded() || at() || !param("p") || tries >= 8) return;
    const timer = setTimeout(() => {
      tries += 1;
      void refetch();
    }, 1000);
    onCleanup(() => clearTimeout(timer));
  });
  const draft = () => {
    const found = at();
    return (loaded()?.items ?? []).filter((i) => i.project === found?.project && i.status === "proposed");
  };

  const send = async (answer: FirstRunAnswer): Promise<boolean> => {
    const found = at();
    if (!found) return false;
    setBusy(true);
    const why = await refusal({ cmd: "first_run", project: found.project, answer });
    setBusy(false);
    if (why !== null) return false;
    bumpBacklog();
    await refetch();
    if (!at()) {
      toast(t("first.done"));
      navigate("/travail", { project: found.project });
    }
    return true;
  };

  const speak = () => {
    if (stopListening) return stopListening();
    stopListening = listen({
      text: (s) => setGoal((now) => `${now} ${s}`.trim()),
      tick: setHeard,
      end: () => {
        stopListening = null;
        setHeard(null);
      },
    });
  };
  const propose = async () => {
    // The repository of the project is read only now, on the person's request.
    if (await send({ step: "draft", goal: goal().trim() || null })) setGoal("");
  };

  return (
    <main class="page pg-first">
      <Show when={at()}>
        {(found) => (
          <section class="card card-pad first">
            <p class="muted">
              {t("first.step", { n: STEPS.indexOf(found().stage) + 1 })} · {projectName(found().project)}
            </p>
            <Switch>
              <Match when={found().stage === "goal"}>
                <h1>{t("first.goal_q")}</h1>
                <form
                  class="first-goal"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void propose();
                  }}
                >
                  <input
                    class="input"
                    type="text"
                    value={heard() === null ? goal() : t("first.listening", { n: heard() ?? 0 })}
                    placeholder={t("first.goal_ph")}
                    aria-label={t("first.goal_q")}
                    onInput={(e) => setGoal(e.currentTarget.value)}
                  />
                  <Show when={"SpeechRecognition" in window || "webkitSpeechRecognition" in window}>
                    <button
                      class={`ib ${heard() === null ? "" : "on"}`}
                      type="button"
                      title={t("first.mic")}
                      aria-label={t("first.mic")}
                      onClick={speak}
                    >
                      <Icon name="mic" />
                    </button>
                  </Show>
                  <button class="btn sm" type="submit" disabled={busy()}>
                    {t("first.propose")}
                  </button>
                </form>
                <Show when={draft().length > 0}>
                  <div class="first-draft">
                    <b>{t("first.draft")}</b>
                    <ul>
                      <For each={draft().slice(0, SHOWN)}>{(item) => <li>{item.title}</li>}</For>
                    </ul>
                    <Show when={draft().length > SHOWN}>
                      <small class="muted">{t("first.draft_more", { n: draft().length - SHOWN })}</small>
                    </Show>
                    <button
                      class="btn primary"
                      type="button"
                      disabled={busy()}
                      onClick={() => void send({ step: "accept" })}
                    >
                      {t("first.accept")}
                    </button>
                  </div>
                </Show>
              </Match>
              <Match when={found().stage === "kind"}>
                <h1>{t("first.kind_q")}</h1>
                <div class="first-choices">
                  <button
                    class="btn"
                    type="button"
                    disabled={busy()}
                    onClick={() => void send({ step: "kind", greenfield: false })}
                  >
                    {t("first.existing")}
                  </button>
                  <button
                    class="btn"
                    type="button"
                    disabled={busy()}
                    onClick={() => void send({ step: "kind", greenfield: true })}
                  >
                    {t("first.greenfield")}
                    <small>{t("first.greenfield_d")}</small>
                  </button>
                </div>
              </Match>
              <Match when={found().stage === "autonomy"}>
                <h1>{t("first.auto_q")}</h1>
                <div class="first-choices">
                  <For each={LEVELS}>
                    {(l) => (
                      <button
                        class={`btn ${l.level === level() ? "primary" : ""}`}
                        type="button"
                        aria-pressed={l.level === level()}
                        disabled={busy()}
                        onClick={() => setLevel(l.level)}
                      >
                        {t(l.label)}
                        <small>{t(`${l.label}_d`)}</small>
                      </button>
                    )}
                  </For>
                </div>
                <button
                  class="btn primary first-go"
                  type="button"
                  disabled={busy()}
                  onClick={() => void send({ step: "autonomy", level: level() })}
                >
                  {t("first.finish")}
                </button>
              </Match>
            </Switch>
            <button
              class="btn ghost sm"
              type="button"
              disabled={busy()}
              onClick={() => void send({ step: "skip" })}
            >
              {t("first.skip")}
            </button>
          </section>
        )}
      </Show>
      <Show when={!at() && pending().length > 0}>
        <section class="card card-pad first first-pick">
          <h1>{t("first.pick_q")}</h1>
          <div class="first-choices">
            <For each={pending()}>
              {(f) => (
                <button class="btn" type="button" onClick={() => setChosen(f.project)}>
                  {projectName(f.project)}
                </button>
              )}
            </For>
          </div>
        </section>
      </Show>
    </main>
  );
}

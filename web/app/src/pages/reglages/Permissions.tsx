import { createSignal, For, Show } from "solid-js";
import { loadState, state } from "../../data";
import { projectName } from "../../format";
import type { AutonomyChoice } from "../../gen/AutonomyChoice";
import { t } from "../../i18n";
import { href, param } from "../../router";
import { LEVELS, levelOf, setLevel } from "../../ui/Autonomy";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import "./reglages.css";

type Profile = "careful" | "balanced" | "hands";
const PROFILE: Record<AutonomyChoice, Profile> = {
  validate_all: "careful",
  validate_deliveries: "balanced",
  autopilot: "hands",
};
const CASES = ["edit", "tests", "install", "delete", "publish"] as const;
/** What each profile does in each case: 0 asks, 1 does it. */
const DOES: Record<(typeof CASES)[number], [number, number, number]> = {
  edit: [0, 1, 1],
  tests: [0, 1, 1],
  install: [0, 0, 1],
  delete: [0, 0, 1],
  publish: [0, 0, 0],
};

const lines = (key: string): string[] => t(key as "perm.careful.do").split("|");

/** The permission profile of a project: three cards, then what happens in five concrete cases. */
export default function Permissions() {
  const [project, setProject] = createSignal(param("project") || state.projects[0]?.id || "");
  return (
    <main class="page pg-perm">
      <header class="page-head">
        <div>
          <h1>{t("perm.title")}</h1>
          <p>{t("perm.sub")}</p>
        </div>
      </header>
      <Show when={state.projects.length > 1}>
        <label class="perm-scope">
          <span class="muted">{t("perm.applies")}</span>
          <select value={project()} onChange={(e) => setProject(e.currentTarget.value)}>
            <For each={state.projects}>
              {(p) => (
                <option value={p.id} selected={p.id === project()}>
                  {projectName(p.id)}
                </option>
              )}
            </For>
          </select>
        </label>
      </Show>
      <Show
        when={loadState() !== "loading"}
        fallback={
          <div class="perm-choices" aria-busy="true">
            <SkeletonWord />
            <For each={[0, 1, 2]}>
              {() => (
                <div class="perm-card">
                  <Skeleton width="50%" />
                  <Skeleton />
                  <Skeleton width="80%" />
                </div>
              )}
            </For>
          </div>
        }
      >
        <div class="perm-choices">
          <For each={LEVELS}>
            {(l) => {
              const p = PROFILE[l];
              return (
                <button
                  type="button"
                  class="perm-card"
                  aria-pressed={levelOf(project()) === l}
                  onClick={() => setLevel(project(), l)}
                >
                  <h3>
                    {t(`lvl.${l}`)}
                    <Show when={p === "balanced"}>
                      <span class="reco">{t("perm.recommended")}</span>
                    </Show>
                  </h3>
                  <p class="muted">{t(`lvl.${l}_note`)}</p>
                  <For each={["do", "ask", "never"] as const}>
                    {(k) => (
                      <>
                        <div class="can-h">{t(`perm.h.${k}`)}</div>
                        <ul class={`can ${k}`}>
                          <For each={lines(`perm.${p}.${k}`)}>{(x) => <li>{x}</li>}</For>
                        </ul>
                      </>
                    )}
                  </For>
                </button>
              );
            }}
          </For>
        </div>
        <section class="perm-when">
          <h2>{t("perm.when")}</h2>
          <div class="perm-tab">
            <table>
              <thead>
                <tr>
                  <th />
                  <For each={LEVELS}>{(l) => <th>{t(`lvl.${l}`)}</th>}</For>
                </tr>
              </thead>
              <tbody>
                <For each={CASES}>
                  {(c) => (
                    <tr>
                      <td>{t(`perm.case.${c}`)}</td>
                      <For each={DOES[c]}>{(d) => <td>{d ? t("perm.does") : t("perm.asks")}</td>}</For>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
        </section>
        <details class="perm-adv">
          <summary>{t("perm.adv")}</summary>
          <p class="muted">
            {t("perm.adv_note")} <a href={href("/settings?adv=1", project())}>{t("perm.adv_open")}</a>
          </p>
        </details>
      </Show>
    </main>
  );
}

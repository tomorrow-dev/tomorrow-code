import { For, type JSX, Show } from "solid-js";
import { projectName } from "../../format";
import type { AutonomyChoice } from "../../gen/AutonomyChoice";
import { t } from "../../i18n";
import { href } from "../../router";
import { LEVELS, levelOf } from "../../ui/Autonomy";
import { SetRow, type Settings, useSettings } from "./Fields";
import "./reglages.css";

/** The words of the user's default level, read in the words of a project's. */
export const GLOBAL_LEVEL: Record<string, AutonomyChoice> = {
  cautious: "validate_all",
  balanced: "validate_deliveries",
  autonomous: "autopilot",
};

/** The level in force at the scope of the page: the project's, or the default of every project. */
export function levelAt(st: Settings): AutonomyChoice {
  if (st.scope() !== "global") return levelOf(st.scope());
  const v = st.find("autonomy")?.value;
  return (v?.t === "text" && GLOBAL_LEVEL[v.v]) || "validate_deliveries";
}

type Profile = "careful" | "balanced" | "hands";
const PROFILE: Record<AutonomyChoice, Profile> = {
  validate_all: "careful",
  validate_deliveries: "balanced",
  autopilot: "hands",
};
const CASES = ["edit", "tests", "install", "delete", "publish"] as const;
/** What each level does in each case: 0 asks, 1 does it. */
const DOES: Record<(typeof CASES)[number], [number, number, number]> = {
  edit: [0, 1, 1],
  tests: [0, 1, 1],
  install: [0, 0, 1],
  delete: [0, 0, 1],
  publish: [0, 0, 0],
};

const lines = (key: string): string[] => t(key as "perm.careful.do").split("|");

/** What the level in force lets me do, in five concrete cases, then the rules and the extensions. The level itself
 * is chosen in one place only, « Agents and autonomy »: here it is read, never offered a second time. */
export function PermissionsSection(props: { children?: JSX.Element }) {
  const st = useSettings();
  const level = () => levelAt(st);
  const at = () => LEVELS.indexOf(level());
  const scope = () => (st.scope() === "global" ? "" : `?scope=${encodeURIComponent(st.scope())}`);
  const who = () =>
    st.scope() === "global" ? t("perm.for_all") : t("perm.for_one", { name: projectName(st.scope()) });
  return (
    <div class="pg-perm">
      <SetRow
        title={t("perm.at", { level: t(`lvl.${level()}`) })}
        hint={who()}
        words={`${t("perm.when")} ${CASES.map((c) => t(`perm.case.${c}`)).join(" ")}`}
        wide
      >
        <div class="perm-body">
          <div class="perm-can">
            <For each={["do", "ask", "never"] as const}>
              {(k) => (
                <div>
                  <b>{t(`perm.h.${k}`)}</b>
                  <ul class={`can ${k}`}>
                    <For each={lines(`perm.${PROFILE[level()]}.${k}`)}>{(x) => <li>{x}</li>}</For>
                  </ul>
                </div>
              )}
            </For>
          </div>
          <table class="perm-tab">
            <caption>{t("perm.when")}</caption>
            <thead>
              <tr>
                <th />
                <For each={LEVELS}>{(l, i) => <th classList={{ on: i() === at() }}>{t(`lvl.${l}`)}</th>}</For>
              </tr>
            </thead>
            <tbody>
              <For each={CASES}>
                {(c) => (
                  <tr>
                    <td>{t(`perm.case.${c}`)}</td>
                    <For each={DOES[c]}>
                      {(d, i) => (
                        <td classList={{ on: i() === at() }}>{d ? t("perm.does") : t("perm.asks")}</td>
                      )}
                    </For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
          <a class="btn sm" href={href(`/settings/agents${scope()}`)}>
            {t("perm.change")}
          </a>
        </div>
      </SetRow>
      <SetRow title={t("perm.ext")} hint={t("perm.ext_h")}>
        <a class="btn sm" href={href("/extensions")}>
          {t("set.open")}
        </a>
      </SetRow>
      <Show when={props.children}>{props.children}</Show>
    </div>
  );
}

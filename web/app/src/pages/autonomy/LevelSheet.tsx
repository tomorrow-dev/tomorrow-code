import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { act } from "../../activity/store";
import { refusalQuiet } from "../../data";
import type { AutonomyChoice } from "../../gen/AutonomyChoice";
import type { AutonomySetting } from "../../gen/AutonomySetting";
import { t } from "../../i18n";
import { Icon } from "../../shell/Icon";
import { LEVELS } from "../../ui/Autonomy";

/** What each level sets: the permissions, the merge and the checks the cards promise. */
const SETS: Record<AutonomyChoice, [string, string, string]> = {
  validate_all: ["cautious", "held", "safe"],
  validate_deliveries: ["balanced", "held", "safe"],
  autopilot: ["autonomous", "auto", "fast"],
};
const KEYS = ["permissions", "merge", "guard"] as const;

/** The level of a project in a sheet: the three cards in full, what the chosen one changes against the settings in
 * force, then « Apply ». */
export function LevelSheet(props: {
  project: string;
  current: AutonomyChoice;
  legacy: boolean;
  settings: AutonomySetting[];
  onClose: () => void;
  applied: () => void;
}) {
  const inForce = (key: (typeof KEYS)[number]) => props.settings.find((s) => s.key === key)?.value;
  const differs = () => SETS[pick()].some((v, i) => inForce(KEYS[i] as (typeof KEYS)[number]) !== v);
  const [pick, setPick] = createSignal(props.current);
  const keys = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));
  const apply = () => {
    const level = pick();
    props.onClose();
    if (level === props.current && !props.legacy && !differs()) return;
    void act({
      label: t("au.lv.set", { level: t(`lvl.${level}`) }),
      target: "au-level",
      key: "au-level",
      run: async () =>
        (await refusalQuiet({
          cmd: "set_setting",
          scope: props.project,
          key: "level",
          value: { t: "text", v: level },
        })) && t("au.lv.failed"),
    }).then((ok) => ok && props.applied());
  };
  return (
    <div class="sheet-scrim" onClick={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="sheet au-lv" role="dialog" aria-modal="true" aria-label={t("au.lv.title")}>
        <div class="sheet-head">
          <b>{t("au.lv.title")}</b>
          <button class="btn ghost icon" type="button" title={t("au.lv.close")} onClick={props.onClose}>
            <Icon name="x" />
          </button>
        </div>
        <div class="au-lv-body">
          <Show when={props.legacy}>
            <p class="au-lv-warn">{t("au.lv.legacy")}</p>
          </Show>
          <div class="au-lv-cards" role="radiogroup" aria-label={t("au.lv.title")}>
            <For each={LEVELS}>
              {(l) => (
                <button
                  type="button"
                  role="radio"
                  class="lvl-card"
                  aria-checked={pick() === l}
                  onClick={() => setPick(l)}
                >
                  <b>
                    {t(`lvl.${l}`)}
                    {l === "validate_deliveries" ? ` · ${t("au.lv.reco")}` : ""}
                  </b>
                  <span>{t(`lvl.${l}_note`)}</span>
                </button>
              )}
            </For>
          </div>
          <h3>{t("au.lv.changes")}</h3>
          <ul class="au-lv-sets">
            <For each={SETS[pick()]}>
              {(v, i) => {
                const now = () => inForce(KEYS[i()] as (typeof KEYS)[number]);
                return (
                  <li>
                    <span class="au-k">{t(`au.k.${KEYS[i()] as "permissions"}`)}</span>
                    <Show when={now() && now() !== v}>
                      <s class="muted">{t(`au.v.${now()}` as "au.v.held")}</s> →{" "}
                    </Show>
                    {t(`au.v.${v}` as "au.v.held")}
                    <Show when={now() === v}>
                      <small class="muted"> · {t("au.lv.same")}</small>
                    </Show>
                  </li>
                );
              }}
            </For>
          </ul>
          <div class="au-lv-foot">
            <button class="btn ghost" type="button" onClick={props.onClose}>
              {t("au.lv.cancel")}
            </button>
            <button class="btn primary" type="button" onClick={apply}>
              {t("au.lv.apply")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

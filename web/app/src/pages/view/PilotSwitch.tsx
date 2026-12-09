import { createSignal, For } from "solid-js";
import { send, state } from "../../data";
import type { AutonomyChoice } from "../../gen/AutonomyChoice";
import type { Pilot } from "../../gen/Pilot";
import { t } from "../../i18n";
import { toast } from "../../ui";

export function PilotSwitch() {
  const on = () => state.settings.autopilot;
  return (
    <button
      class="sw-btn"
      type="button"
      aria-pressed={on()}
      title={t("view.pilot_title")}
      onClick={() => {
        const next = !on();
        void send({ cmd: "set_autopilot_global", enabled: next });
        toast(next ? t("view.pilot_on") : t("view.pilot_off"), {
          undo: () => void send({ cmd: "set_autopilot_global", enabled: !next }),
          ms: 5000,
        });
      }}
    >
      <span class="sw" />
      <span class="txt-sm">{t("view.pilot")}</span>
    </button>
  );
}

const PILOTS: Pilot[] = ["off", "validate", "day", "always"];
const LEVELS: AutonomyChoice[] = ["validate_all", "validate_deliveries", "autopilot"];

/** The level of autonomy of one project as one choice (« Je valide tout », « Je valide les
 * livraisons », « Autopilote »), the pilot and the guard profile it sets under « Avancé », and
 * « Suivant », the next item of its backlog now. */
export function ProjectPilot(props: { project: string }) {
  const pilot = () => state.projects.find((p) => p.id === props.project)?.pilot ?? "always";
  const [chosen, setGuard] = createSignal<string | null>(null);
  const guard = () => chosen() ?? state.projects.find((p) => p.id === props.project)?.guard ?? "fast";
  const level = () => state.projects.find((p) => p.id === props.project)?.level ?? "validate_deliveries";
  const setLevel = (next: AutonomyChoice) => {
    const was = level();
    if (next === was) return;
    const send_ = (v: AutonomyChoice) =>
      send({ cmd: "set_setting", scope: props.project, key: "level", value: { t: "text", v } });
    void send_(next);
    toast(t("lvl.set", { level: t(`lvl.${next}`) }), { undo: () => void send_(was), ms: 5000 });
  };
  const choose = (next: Pilot) => {
    const was = pilot();
    if (next === was) return;
    void send({ cmd: "set_pilot", project: props.project, pilot: next });
    toast(t("view.pilot_set", { mode: t(`view.pilot.${next}`) }), {
      undo: () => void send({ cmd: "set_pilot", project: props.project, pilot: was }),
      ms: 5000,
    });
  };
  const setProfile = (profile: string) => {
    setGuard(profile);
    void send({
      cmd: "set_setting",
      scope: props.project,
      key: "guardProfile",
      value: { t: "text", v: profile },
    });
  };
  return (
    <>
      <span class="seg sm" role="group" aria-label={t("lvl.title")}>
        <For each={LEVELS}>
          {(l) => (
            <button type="button" aria-pressed={level() === l} onClick={() => setLevel(l)}>
              {t(`lvl.${l}`)}
            </button>
          )}
        </For>
      </span>
      <details class="pilot-adv">
        <summary class="txt-sm">{t("view.pilot_advanced")}</summary>
        <span class="adv">
          <span class="seg sm" role="group" aria-label={t("view.pilot_project_title")}>
            <For each={PILOTS}>
              {(p) => (
                <button type="button" aria-pressed={pilot() === p} onClick={() => choose(p)}>
                  {t(`view.pilot.${p}`)}
                </button>
              )}
            </For>
          </span>
          <span class="seg sm" role="group" aria-label={t("view.guard")}>
            <For each={["fast", "safe"]}>
              {(g) => (
                <button
                  type="button"
                  aria-pressed={guard() === g}
                  title={t(`view.guard.${g as "fast" | "safe"}`)}
                  onClick={() => setProfile(g)}
                >
                  {g}
                </button>
              )}
            </For>
          </span>
        </span>
      </details>
      <button
        class="pill-b"
        type="button"
        title={t("view.next_title")}
        onClick={() => {
          void send({ cmd: "pilot_next", project: props.project });
          toast(t("view.next_sent"));
        }}
      >
        <span class="lbl">{t("view.next")}</span>
      </button>
    </>
  );
}

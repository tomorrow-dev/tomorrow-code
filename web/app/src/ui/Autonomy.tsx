import { createSignal, For, Show } from "solid-js";
import { refusal, state } from "../data";
import type { AutonomyChoice } from "../gen/AutonomyChoice";
import { t } from "../i18n";
import { toast } from "../ui";

/** From the least to the most on its own: Careful, Balanced, Hands-off. */
export const LEVELS: AutonomyChoice[] = ["validate_all", "validate_deliveries", "autopilot"];

/** The level of autonomy of a project, Balanced when it has none yet. */
export const levelOf = (project: string): AutonomyChoice =>
  state.projects.find((p) => p.id === project)?.level ?? "validate_deliveries";

/** The level the daemon refused to save, said by the picker with « Retry »: nothing changed. */
const [failed, setFailed] = createSignal<{ project: string; level: AutonomyChoice } | null>(null);

/** Sets the level of one project, with Undo. */
export function setLevel(project: string, next: AutonomyChoice): void {
  const was = levelOf(project);
  if (next === was) return;
  const write = (v: AutonomyChoice) =>
    refusal({ cmd: "set_setting", scope: project, key: "level", value: { t: "text", v } });
  setFailed(null);
  void write(next).then((why) => {
    if (why === null)
      toast(t("lvl.set", { level: t(`lvl.${next}`) }), { undo: () => void write(was), ms: 5000 });
    else setFailed({ project, level: next });
  });
}

/**
 * The three levels of autonomy as one control, the same in Settings, Permissions and the session chip:
 * three exclusive choices and, when `note` is set, the sentence of what the chosen one changes.
 */
export function AutonomyPicker(props: { project: string; note?: boolean }) {
  return (
    <div class="autonomy">
      <div class="seg" role="group" aria-label={t("lvl.title")}>
        <For each={LEVELS}>
          {(l) => (
            <button
              type="button"
              aria-pressed={levelOf(props.project) === l}
              onClick={() => setLevel(props.project, l)}
            >
              {t(`lvl.${l}`)}
            </button>
          )}
        </For>
      </div>
      <Show when={failed()?.project === props.project ? failed() : null}>
        {(f) => (
          <p class="autonomy-err" role="alert">
            {t("lvl.failed")}{" "}
            <button type="button" class="btn sm" onClick={() => setLevel(props.project, f().level)}>
              {t("state.retry")}
            </button>
          </p>
        )}
      </Show>
      {props.note && <p class="muted autonomy-note">{t(`lvl.${levelOf(props.project)}_note`)}</p>}
    </div>
  );
}

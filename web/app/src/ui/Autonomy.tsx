import { createSignal, For, Show } from "solid-js";
import { refusal, setState, state } from "../data";
import type { Autonomy } from "../gen/Autonomy";
import type { AutonomyChoice } from "../gen/AutonomyChoice";
import { t } from "../i18n";
import { toast } from "../ui";
import "./autonomy.css";

/** From the least to the most on its own: Autopilot off, each delivery approved, automatic delivery. */
export const LEVELS: AutonomyChoice[] = ["validate_all", "validate_deliveries", "autopilot"];

/** The level of a session's autonomy, said with the words of the project levels. */
export const CHOICE: Record<Autonomy, AutonomyChoice> = {
  cautious: "validate_all",
  balanced: "validate_deliveries",
  autonomous: "autopilot",
};

/** The level of autonomy of a project, each delivery approved when it has none yet. */
export const levelOf = (project: string): AutonomyChoice =>
  state.projects.find((p) => p.id === project)?.level ?? "validate_deliveries";

/** The level the daemon refused to save, said by the picker with « Retry »: nothing changed. */
const [failed, setFailed] = createSignal<{ project: string; level: AutonomyChoice } | null>(null);

/** Sets the level of one project, with Undo. The choice shows at once; the daemon confirms it with the project it sends
 * again, a refusal puts the level of before back. */
export function setLevel(project: string, next: AutonomyChoice): void {
  const was = levelOf(project);
  if (next === was) return;
  const shown = (v: AutonomyChoice) => setState("projects", (p) => p.id === project, "level", v);
  const write = (v: AutonomyChoice) => {
    const back = levelOf(project);
    shown(v);
    return refusal({ cmd: "set_setting", scope: project, key: "level", value: { t: "text", v } }).then(
      (why) => {
        if (why !== null && levelOf(project) === v) shown(back);
        return why;
      },
    );
  };
  setFailed(null);
  void write(next).then((why) => {
    if (why === null)
      toast(t("lvl.set", { level: t(`lvl.${next}`) }), { undo: () => void write(was), ms: 5000 });
    else setFailed({ project, level: next });
  });
}

/** The two ways the Autopilot delivers once it is on. */
const ON: AutonomyChoice[] = ["validate_deliveries", "autopilot"];

/**
 * The Autopilot of a project as one control, the same in Settings and the toolbar of a project (ADR 0023): an On/Off
 * switch, then, the Autopilot on, the choice between approving each delivery and automatic delivery, two cards that share
 * the width, each with its word and, when `note` is set, the sentence of what it changes; without `note`, one line of
 * buttons (the sentence stays in the tooltip). Arrow keys move the choice.
 */
export function AutonomyPicker(props: {
  project: string;
  note?: boolean;
  /** A level that is not a project's (the default of every project), and how it is changed. */
  level?: AutonomyChoice;
  pick?: (level: AutonomyChoice) => void;
}) {
  const level = () => props.level ?? levelOf(props.project);
  const on = () => level() !== "validate_all";
  const at = () => ON.indexOf(level());
  const choose = (l: AutonomyChoice) => (props.pick ? props.pick(l) : setLevel(props.project, l));
  const move = (e: KeyboardEvent, i: number) => {
    const d =
      e.key === "ArrowRight" || e.key === "ArrowDown"
        ? 1
        : e.key === "ArrowLeft" || e.key === "ArrowUp"
          ? -1
          : 0;
    if (!d) return;
    e.preventDefault();
    const next = (i + d + ON.length) % ON.length;
    choose(ON[next] as AutonomyChoice);
    ((e.currentTarget as HTMLElement).parentElement?.children[next] as HTMLElement | undefined)?.focus();
  };
  return (
    <div class="autonomy">
      <button
        type="button"
        role="switch"
        class="btn sm lvl-switch"
        aria-checked={on()}
        title={props.note ? undefined : t("lvl.validate_all_note")}
        onClick={() => choose(on() ? "validate_all" : "validate_deliveries")}
      >
        {t("lvl.title")} · {on() ? t("lvl.on") : t("lvl.validate_all")}
      </button>
      {props.note && !on() && <p class="lvl-off">{t("lvl.validate_all_note")}</p>}
      <div
        hidden={!on()}
        class="lvl-pick"
        classList={{ compact: !props.note }}
        role="radiogroup"
        aria-label={t("lvl.title")}
      >
        <For each={ON}>
          {(l, i) => (
            <button
              type="button"
              role="radio"
              class="lvl-card"
              aria-checked={at() === i()}
              tabindex={at() === i() || (at() < 0 && i() === 0) ? 0 : -1}
              disabled={!on()}
              title={props.note ? undefined : t(`lvl.${l}_note`)}
              onClick={() => choose(l)}
              onKeyDown={(e) => move(e, i())}
            >
              <b>{t(`lvl.${l}`)}</b>
              {props.note && <span>{t(`lvl.${l}_note`)}</span>}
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
    </div>
  );
}

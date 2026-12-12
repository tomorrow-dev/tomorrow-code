import { Show } from "solid-js";
import { send, state } from "../../data";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { lastPace } from "../backlog/pace";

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
      <Show when={on() && lastPace()}>
        {(p) => <span class="txt-sm muted">{t("view.pilot_pace", { n: p().hour })}</span>}
      </Show>
    </button>
  );
}

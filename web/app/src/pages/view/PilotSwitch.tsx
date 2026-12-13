import { createResource, createSignal, onCleanup, Show } from "solid-js";
import { send, state } from "../../data";
import type { AutonomyView } from "../../gen/AutonomyView";
import { t } from "../../i18n";
import { getJson } from "../../net";
import { toast } from "../../ui";
import { paceReason } from "../autonomy/engine";
import { lastPace } from "../backlog/pace";

/** The switch of the pilot, everywhere; its pace opens what it delivered and how far it goes on `project`. */
export function PilotSwitch(props: { project?: string }) {
  const on = () => state.settings.autopilot;
  /** What the pilot delivered, said only once it delivered something: « 0/h » told nothing. */
  const delivered = () => (on() && (lastPace()?.day.length ?? 0) > 0 ? lastPace() : null);
  const [open, setOpen] = createSignal(false);
  const [view] = createResource(
    () => (open() && props.project ? props.project : null),
    (p): Promise<AutonomyView | null> =>
      getJson<AutonomyView>(`/api/autonomy?p=${encodeURIComponent(p)}`).catch(() => null),
  );
  let box: HTMLSpanElement | undefined;
  const away = (e: PointerEvent) => box && !box.contains(e.target as Node) && setOpen(false);
  const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
  document.addEventListener("pointerdown", away);
  document.addEventListener("keydown", esc);
  onCleanup(() => {
    document.removeEventListener("pointerdown", away);
    document.removeEventListener("keydown", esc);
  });
  return (
    <span class="pilot-sw" ref={box}>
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
      <Show when={delivered()}>
        {(p) => (
          <>
            <button
              class="btn sm ghost pilot-pace"
              type="button"
              aria-expanded={open()}
              aria-label={t("view.pilot_detail")}
              onClick={() => setOpen((o) => !o)}
            >
              {p().hour > 0
                ? t("view.pilot_pace", { n: p().hour })
                : t("view.pilot_pace_day", { n: p().day.length })}
            </button>
            <Show when={open()}>
              <div class="pilot-pop card" role="dialog" aria-label={t("view.pilot_detail")}>
                <p>{t("view.pilot_hour", { n: p().hour })}</p>
                <p>{t("view.pilot_day", { n: p().day.length })}</p>
                <Show when={view()?.pace}>
                  {(pace) => (
                    <p class="muted">
                      {t("view.pilot_running", { n: pace().running })}
                      <Show when={paceReason(pace().reason)}>{(why) => ` · ${why()}`}</Show>
                    </p>
                  )}
                </Show>
              </div>
            </Show>
          </>
        )}
      </Show>
    </span>
  );
}

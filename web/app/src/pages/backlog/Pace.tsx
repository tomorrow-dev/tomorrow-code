import { For, Show } from "solid-js";
import { t } from "../../i18n";
import { plainText } from "../session/md";
import type { Pace } from "./pace";

/** One discreet line of the Autopilot's heartbeat and pace, its detail (the tickets of the last day) on click. */
export function PaceLine(props: { pace: Pace }) {
  const time = (s: number) =>
    new Date(s * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return (
    <details class="wk-pace muted txt-sm">
      <summary>
        {t("wk.beat", { f: props.pace.framing, d: props.pace.doing, y: props.pace.you })} ·{" "}
        {t("wk.pace", { n: props.pace.hour, d: props.pace.day.length })}
      </summary>
      <Show when={props.pace.day.length > 0} fallback={<p>{t("wk.pace_none")}</p>}>
        <ul>
          <For each={props.pace.day}>
            {(i) => (
              <li>
                <span class="mono">{time(i.done_at ?? 0)}</span> {plainText(i.title)}
              </li>
            )}
          </For>
        </ul>
      </Show>
    </details>
  );
}

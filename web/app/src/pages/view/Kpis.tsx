import { Show } from "solid-js";
import { working } from "../../data";
import { queue } from "../../decisions";
import { t } from "../../i18n";
import { summary } from "./period";

/** The figures of the period in one sentence; the detail lives on the Capacity page. */
export function Kpis() {
  return (
    <p class="kpis">
      {t("kpi.delivered", { n: summary()?.delivered ?? 0 })} · {t("kpi.working", { n: working() })}
      <Show when={queue().length > 0}>
        {" · "}
        <b>{t("kpi.waiting", { n: queue().length })}</b>
      </Show>
    </p>
  );
}

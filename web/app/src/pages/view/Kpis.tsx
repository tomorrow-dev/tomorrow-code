import { Show } from "solid-js";
import { working } from "../../data";
import { queue } from "../../decisions";
import { t } from "../../i18n";
import { summary } from "./period";

/** The figures of the period in one sentence; the detail lives on the Capacity page. */
export function Kpis() {
  const parts = () =>
    [
      (summary()?.delivered ?? 0) > 0 ? t("kpi.delivered", { n: summary()?.delivered ?? 0 }) : "",
      working() > 0 ? t("kpi.working", { n: working() }) : "",
    ].filter(Boolean);
  return (
    <Show when={parts().length > 0 || queue().length > 0}>
      <p class="kpis">
        {parts().join(" · ")}
        <Show when={queue().length > 0}>
          {parts().length > 0 ? " · " : ""}
          <b>{t("kpi.waiting", { n: queue().length })}</b>
        </Show>
      </p>
    </Show>
  );
}

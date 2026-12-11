import { createMemo, For, Show, useContext } from "solid-js";
import { state } from "../../data";
import type { CompatReport } from "../../gen/CompatReport";
import type { CompatState } from "../../gen/CompatState";
import { t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { project } from "../../router";
import { Empty } from "../../ui/Empty";
import { ErrorCard } from "../../ui/ErrorCard";
import { Row } from "../../ui/Row";
import { Skeleton } from "../../ui/Skeleton";
import { Query, SetRow, useSettings } from "./Fields";
import "./reglages.css";

/** The line of `tmrw alias`: a command, the same in every language. */
const ALIAS = "alias claude=tmrw";

/** The color of a state, among those of the badges. */
const TONE: Record<CompatState, string> = {
  applied: "done",
  equivalent: "run",
  different: "you",
  unsupported: "",
};

/** What tmrw reads of Claude Code for the project in view, how it takes each thing, and what it writes there. */
export function CompatSection() {
  const st = useSettings();
  const q = useContext(Query);
  const pid = createMemo(() => {
    const id = st.scope() === "global" ? project() : st.scope();
    return (state.projects.find((p) => p.id === id) ?? state.projects[0])?.id ?? "";
  });
  const [report, { refetch }] = createResource(
    () => (!q() && pid()) || false,
    (p): Promise<CompatReport> => getJson(`/api/compat?p=${encodeURIComponent(p)}`),
  );
  const read = () => (report()?.items ?? []).filter((i) => i.state !== "unsupported");
  const unread = () => (report()?.items ?? []).filter((i) => i.state === "unsupported");
  return (
    <div class="pg-compat">
      <SetRow title={t("compat.back")} hint={t("compat.back_h")} words="claude compatibilité compatibility" />
      <SetRow title={t("compat.alias")} hint={t("compat.alias_h")} words="claude alias tmrw" wide>
        <code class="compat-alias">{ALIAS}</code>
      </SetRow>
      <Show when={!q() && !pid()}>
        <Empty icon="folder" text={t("compat.no_project")} />
      </Show>
      <Show when={!q() && pid()}>
        <Show when={report.error}>
          <ErrorCard what={t("compat.what")} retry={refetch} />
        </Show>
        <Show
          when={report()}
          fallback={
            <Show when={!report.error}>
              <div aria-busy="true">
                <For each={[0, 1, 2, 3]}>{() => <Skeleton height="36px" />}</For>
              </div>
            </Show>
          }
        >
          <h3 class="compat-h">{t("compat.read")}</h3>
          <Show when={read().length > 0} fallback={<Empty icon="file" text={t("compat.none")} />}>
            <div class="compat-list">
              <For each={[...read(), ...unread()]}>
                {(i) => (
                  <Row
                    title={<span title={i.files.join("\n")}>{t(`compat.${i.thing}`)}</span>}
                    meta={t(`compat.${i.thing}_h`)}
                  >
                    <span class={`sbadge ${TONE[i.state]}`}>{t(`compat.st.${i.state}`)}</span>
                  </Row>
                )}
              </For>
            </div>
          </Show>
          <h3 class="compat-h">{t("compat.writes")}</h3>
          <p class="compat-lead">{t("compat.writes_h")}</p>
          <div class="compat-list">
            <For each={report()?.writes ?? []}>
              {(w) => <Row title={<code>{t(`compat.w.${w}`)}</code>} meta={t(`compat.w.${w}_h`)} />}
            </For>
          </div>
        </Show>
      </Show>
    </div>
  );
}

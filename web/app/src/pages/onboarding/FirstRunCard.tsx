import { Show } from "solid-js";
import { projectName } from "../../format";
import { t } from "../../i18n";
import { createResource } from "../../resource";
import { navigate, project } from "../../router";
import { backlogStamp, loadBacklog } from "../backlog/backlog";

/** On the Home: a project whose first launch is not over offers to pick it up where it was left. */
export default function FirstRunCard() {
  const [data] = createResource(() => ({ p: "", v: backlogStamp() }), loadBacklog, { initialValue: null });
  const at = () => {
    const d = data();
    return d && d !== "error" ? d.first_run.find((f) => !project() || f.project === project()) : undefined;
  };
  return (
    <Show when={at()}>
      {(found) => (
        <button
          class="card card-pad first-card"
          type="button"
          onClick={() => navigate("/demarrer", { project: found().project })}
        >
          <b>{t("first.card", { name: projectName(found().project) })}</b>
          <small class="muted">{t("first.card_d")}</small>
        </button>
      )}
    </Show>
  );
}

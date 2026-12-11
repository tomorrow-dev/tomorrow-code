import { createResource, For, Show } from "solid-js";
import { refusal } from "../../data";
import type { ProjectView } from "../../gen/ProjectView";
import { t } from "../../i18n";
import { bumpBacklog } from "./backlog";
import { Charts, loadMetrics } from "./Flow";

function Saved(props: { v: ProjectView }) {
  const [metrics] = createResource(
    () => ({ p: props.v.project, f: props.v.view.filter }),
    (k) => loadMetrics(k.p, k.f),
  );
  const remove = async () => {
    const why = await refusal({ cmd: "view_remove", project: props.v.project, slug: props.v.slug });
    if (why === null) bumpBacklog();
  };
  return (
    <article class="card card-pad rm-ms" data-content>
      <b class="rm-title">{props.v.view.name}</b>
      <Show when={metrics()}>{(m) => <Charts m={m()} />}</Show>
      <button class="btn sm" type="button" onClick={() => void remove()}>
        {t("dash.remove")}
      </button>
    </article>
  );
}

/** The curves of the filter in use, and the views the project keeps with theirs. */
export default function Dash(props: { project: string; filter: string; views: ProjectView[] }) {
  const [metrics] = createResource(
    () => ({ p: props.project, f: props.filter.trim() }),
    (k) => loadMetrics(k.p, k.f),
  );
  return (
    <section class="rm-dash" aria-label={t("rm.follow")}>
      <Show when={metrics()}>{(m) => <Charts m={m()} />}</Show>
      <For each={props.views.filter((v) => v.view.chart !== null && v.project === props.project)}>
        {(v) => <Saved v={v} />}
      </For>
    </section>
  );
}

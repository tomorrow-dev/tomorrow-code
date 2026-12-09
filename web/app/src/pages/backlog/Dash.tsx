import { createResource, createSignal, For, Show } from "solid-js";
import { refusal } from "../../data";
import type { ProjectView } from "../../gen/ProjectView";
import { t } from "../../i18n";
import { toast } from "../../ui";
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

/** The dashboard of a filter: its figures and curves, kept under a name when the person wants. */
export default function Dash(props: { project: string; views: ProjectView[] }) {
  const [filter, setFilter] = createSignal("");
  const [name, setName] = createSignal("");
  const [metrics] = createResource(
    () => ({ p: props.project, f: filter().trim() }),
    (k) => loadMetrics(k.p, k.f),
  );
  const save = async () => {
    const why = await refusal({
      cmd: "view_save",
      project: props.project,
      view: {
        name: name().trim(),
        layout: "list",
        filter: filter().trim(),
        group: "status",
        sort: "rank",
        chart: { kind: "burnup", by: "week" },
      },
    });
    if (why === null) {
      toast(t("dash.saved", { name: name().trim() }));
      setName("");
      bumpBacklog();
    }
  };
  return (
    <section class="rm-dash" aria-label={t("rm.follow")}>
      <div class="rm-dash-form">
        <input
          type="text"
          value={filter()}
          placeholder={t("dash.filter")}
          aria-label={t("dash.filter")}
          onInput={(e) => setFilter(e.currentTarget.value)}
        />
        <input
          type="text"
          value={name()}
          placeholder={t("dash.name")}
          aria-label={t("dash.name")}
          onInput={(e) => setName(e.currentTarget.value)}
        />
        <button class="btn sm" type="button" disabled={!name().trim()} onClick={() => void save()}>
          {t("dash.keep")}
        </button>
      </div>
      <Show when={metrics()}>{(m) => <Charts m={m()} />}</Show>
      <For each={props.views.filter((v) => v.view.chart !== null && v.project === props.project)}>
        {(v) => <Saved v={v} />}
      </For>
    </section>
  );
}

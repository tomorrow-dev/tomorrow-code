import { createSignal, For, lazy, Show } from "solid-js";
import { refusal } from "../../data";
import type { ProjectView } from "../../gen/ProjectView";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { bumpBacklog } from "./backlog";
import { CHIPS, type Chip } from "./rows";
import type { View } from "./work";

const Dash = lazy(() => import("./Dash"));

export interface Saved {
  name: string;
  layout: View;
  filter: string;
  group: "state" | "milestone";
}

const KEY = "tmrw.work.views";
const read = (): Saved[] => {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "[]") as Saved[];
  } catch {
    return [];
  }
};

/** What the bar hides: the quick views, the views kept by name and the curves of the filter. */
export default function Advanced(props: {
  layout: View;
  filter: string;
  chip: Chip;
  setChip: (c: Chip) => void;
  applyView: (v: Saved) => void;
  /** The project the charts follow, and the dashboards it keeps. */
  project: string;
  views: ProjectView[];
}) {
  const [views, setViews] = createSignal(read());
  const [name, setName] = createSignal("");
  const save = async (e: Event) => {
    e.preventDefault();
    const n = name().trim();
    if (!n) return;
    const next = [
      ...views().filter((v) => v.name !== n),
      { name: n, layout: props.layout, filter: props.filter, group: "state" as const },
    ];
    localStorage.setItem(KEY, JSON.stringify(next));
    setViews(next);
    setName("");
    toast(t("wk.view_saved", { name: n }));
    if (!props.project) return;
    const why = await refusal({
      cmd: "view_save",
      project: props.project,
      view: {
        name: n,
        layout: props.layout,
        filter: props.filter.trim(),
        group: "status",
        sort: "rank",
        chart: { kind: "burnup", by: "week" },
      },
    });
    if (why === null) bumpBacklog();
  };
  return (
    <section class="wk-adv" aria-label={t("wk.views")}>
      <div class="chips" role="group" aria-label={t("wl.views")}>
        <For each={CHIPS}>
          {(c) => (
            <button
              class="chip"
              type="button"
              aria-pressed={props.chip === c.id}
              onClick={() => props.setChip(c.id)}
            >
              {t(c.label)}
            </button>
          )}
        </For>
        <For each={views()}>
          {(v) => (
            <button class="chip" type="button" onClick={() => props.applyView(v)}>
              {v.name}
            </button>
          )}
        </For>
      </div>
      <form class="wk-field" onSubmit={(e) => void save(e)}>
        <span class="muted">{t("wk.save_view")}</span>
        <input
          class="input"
          type="text"
          name="view"
          placeholder={t("wk.view_name")}
          aria-label={t("wk.view_name")}
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
        />
      </form>
      <Show when={props.project}>
        <Dash project={props.project} filter={props.filter} views={props.views} />
      </Show>
    </section>
  );
}

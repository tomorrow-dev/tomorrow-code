import { createSignal, For, lazy, Show } from "solid-js";
import type { ProjectView } from "../../gen/ProjectView";
import { t } from "../../i18n";
import { toast } from "../../ui";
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

/** What the simple screen hides: grouping, the longest path and the views kept by name. */
export default function Advanced(props: {
  group: "state" | "milestone";
  setGroup: (g: "state" | "milestone") => void;
  critical: boolean;
  setCritical: (c: boolean) => void;
  layout: View;
  filter: string;
  applyView: (v: Saved) => void;
  /** The project the charts follow, and the dashboards it keeps. */
  project: string;
  views: ProjectView[];
}) {
  const [views, setViews] = createSignal(read());
  const [name, setName] = createSignal("");
  const save = (e: Event) => {
    e.preventDefault();
    const n = name().trim();
    if (!n) return;
    const next = [
      ...views().filter((v) => v.name !== n),
      { name: n, layout: props.layout, filter: props.filter, group: props.group },
    ];
    localStorage.setItem(KEY, JSON.stringify(next));
    setViews(next);
    setName("");
    toast(t("wk.view_saved", { name: n }));
  };
  return (
    <section class="wk-adv-panel card card-pad" aria-label={t("wk.advanced")}>
      <label class="wk-field">
        <span class="muted">{t("wk.group")}</span>
        <select
          class="input"
          value={props.group}
          onChange={(e) => props.setGroup(e.currentTarget.value as "state" | "milestone")}
        >
          <option value="state">{t("wk.by_state")}</option>
          <option value="milestone">{t("wk.by_milestone")}</option>
        </select>
      </label>
      <Show when={props.layout === "timeline"}>
        <label class="wk-check">
          <input
            type="checkbox"
            checked={props.critical}
            onChange={(e) => props.setCritical(e.currentTarget.checked)}
          />
          {t("wk.critical")}
        </label>
      </Show>
      <form class="wk-field" onSubmit={save}>
        <span class="muted">{t("wk.save_view")}</span>
        <input
          class="input"
          type="text"
          placeholder={t("wk.view_name")}
          aria-label={t("wk.view_name")}
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
        />
      </form>
      <Show when={views().length > 0}>
        <div class="chips" role="group" aria-label={t("wk.views")}>
          <For each={views()}>
            {(v) => (
              <button class="chip" type="button" onClick={() => props.applyView(v)}>
                {v.name}
              </button>
            )}
          </For>
        </div>
      </Show>
      <Show when={props.project}>
        <Dash project={props.project} views={props.views} />
      </Show>
    </section>
  );
}

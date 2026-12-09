import { For, Show } from "solid-js";
import { plainDate } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import { t } from "../../i18n";
import { Rich } from "../session/Rich";
import { dueOf, GROUPS, type Group, groupOf } from "./rows";

/** The date of a `YYYY-MM-DD` day, said short ("Dec 17"). */
export const dayLabel = (day: string): string => plainDate(Date.parse(`${day}T12:00:00`) / 1000);

export function Dot(props: { kind: string }) {
  return <i class={`wl-dot ${props.kind}`} aria-hidden="true" />;
}

/** The items grouped by what the person has to do about them, the one that needs them first. */
export default function List(props: {
  items: BacklogItem[];
  milestone: (i: BacklogItem) => BacklogMilestone | undefined;
  current: string | null;
  picked: Set<string>;
  open: (i: BacklogItem) => void;
  showDone: boolean;
  toggleDone: () => void;
  sortIdeas: () => void;
  showProject: boolean;
  project: (i: BacklogItem) => string;
}) {
  const of = (g: Group) => props.items.filter((i) => groupOf(i) === g);
  return (
    <div class="wl-list" data-content>
      <For each={GROUPS}>
        {(g) => (
          <Show when={of(g.id).length > 0}>
            <section aria-label={t(g.label)}>
              <div class="wl-group">
                <Dot kind={g.dot} />
                <b>{t(g.label)}</b>
                <span class="wl-n">{of(g.id).length}</span>
                <Show when={g.id === "ideas"}>
                  <button class="wl-link" type="button" onClick={props.sortIdeas}>
                    {t("wl.sort", { n: of(g.id).length })}
                  </button>
                </Show>
                <Show when={g.id === "done"}>
                  <button
                    class="wl-link"
                    type="button"
                    aria-expanded={props.showDone}
                    onClick={props.toggleDone}
                  >
                    {props.showDone ? t("wl.hide") : t("wl.show")}
                  </button>
                </Show>
              </div>
              <Show when={g.id !== "done" || props.showDone}>
                <For each={of(g.id)}>
                  {(item) => {
                    const ms = () => props.milestone(item);
                    const due = () => dueOf(item, ms());
                    return (
                      <button
                        class="wl-row"
                        classList={{
                          current: props.current === item.id,
                          picked: props.picked.has(item.id),
                          done: g.id === "done",
                        }}
                        type="button"
                        data-id={item.id}
                        aria-current={props.current === item.id ? "true" : undefined}
                        onClick={() => props.open(item)}
                      >
                        <Dot kind={g.dot} />
                        <span class="wl-main">
                          <span class="wl-ti">
                            <Rich text={item.title} />
                          </span>
                          <span class="wl-meta">
                            <Show when={ms()}>{(m) => <span class="wl-ms">{m().title}</span>}</Show>
                            <Show when={props.showProject}>
                              <span class="wl-ms">{props.project(item)}</span>
                            </Show>
                            <Show when={g.id !== "ideas"}>
                              <span>{item.assignee === "agent" ? t("wl.agent") : t("wl.you")}</span>
                            </Show>
                          </span>
                        </span>
                        <span class="wl-date">
                          {due() ? dayLabel(due() as string) : g.id === "ideas" ? "" : "—"}
                        </span>
                      </button>
                    );
                  }}
                </For>
              </Show>
            </section>
          </Show>
        )}
      </For>
    </div>
  );
}

import { createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import type { BacklogItem } from "../../gen/BacklogItem";
import { t } from "../../i18n";
import { Icon } from "../../shell/Icon";
import { plainText } from "../session/md";
import { Rich } from "../session/Rich";
import { covered, duplicates, typing } from "./keys";

type Verdict = "yes" | "later" | "no";

/** The ideas the assistant found, one at a time: each answer is one tap, can be undone, and brings the next. */
export default function Triage(props: {
  ideas: BacklogItem[];
  items: BacklogItem[];
  milestone: (i: BacklogItem) => string | undefined;
  answer: (i: BacklogItem, v: Verdict) => Promise<void>;
  merge: (from: BacklogItem, into: BacklogItem) => void;
  back: () => void;
}) {
  const total = props.ideas.length;
  const [gone, setGone] = createSignal<Set<string>>(new Set());
  const left = createMemo(() => props.ideas.filter((i) => !gone().has(i.id)));
  const idea = () => left()[0];
  const twin = () => {
    const i = idea();
    return i ? duplicates(i, props.items)[0] : undefined;
  };
  const decide = (v: Verdict) => {
    const i = idea();
    if (!i) return;
    setGone((g) => new Set(g).add(i.id));
    void props.answer(i, v);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || typing(e.target) || covered() || e.ctrlKey || e.metaKey || e.altKey) return;
    const v = ({ a: "yes", l: "later", x: "no" } as const)[e.key.toLowerCase() as "a" | "l" | "x"];
    if (!v) return;
    e.preventDefault();
    decide(v);
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));

  return (
    <section class="wt" aria-label={t("wt.title")}>
      <header class="wl-head">
        <button class="wl-link wt-back" type="button" onClick={props.back}>
          <Icon name="left" /> {t("wt.back")}
        </button>
        <h1>{t("wt.title")}</h1>
        <Show when={idea()}>
          <p class="muted">{t("wt.count", { i: Math.min(total - left().length + 1, total), n: total })}</p>
        </Show>
      </header>
      <Show
        when={idea()}
        fallback={
          <div class="wl-empty" data-content>
            <span class="wl-art" aria-hidden="true">
              <Icon name="check" />
            </span>
            <b>{t("wt.clear_t")}</b>
            <p class="muted">{t("wt.clear_p")}</p>
          </div>
        }
      >
        {(i) => (
          <>
            <article class="wt-card" data-content>
              <span class="wi-pill">{t("wt.idea")}</span>
              <small class="muted">
                {props.milestone(i())
                  ? t("wt.origin_ms", { milestone: props.milestone(i()) as string })
                  : t("wt.origin")}
              </small>
              <h2>
                <Rich text={i().title} />
              </h2>
              <p>
                <b>{t("wt.if_add")}</b> {t("wt.if_add_says")}
              </p>
              <p>
                <b>{t("wt.if_skip")}</b> {t("wt.if_skip_says")}
              </p>
              <Show when={twin()}>
                {(w) => (
                  <button
                    class="wl-link"
                    type="button"
                    title={t("triage.merge_hint", { title: plainText(w().title) })}
                    onClick={() => props.merge(i(), w())}
                  >
                    {t("triage.merge")}
                  </button>
                )}
              </Show>
              <div class="wt-acts">
                <button class="btn primary" type="button" onClick={() => decide("yes")}>
                  {t("wt.add")} <kbd class="wl-kbd">A</kbd>
                </button>
                <button class="btn" type="button" onClick={() => decide("later")}>
                  {t("wt.later")} <kbd class="wl-kbd">L</kbd>
                </button>
                <button class="btn ghost" type="button" onClick={() => decide("no")}>
                  {t("wt.never")} <kbd class="wl-kbd">X</kbd>
                </button>
              </div>
            </article>
            <Show when={left().length > 1}>
              <details class="wt-more" data-content>
                <summary>{t("wt.more", { n: left().length - 1 })}</summary>
                <ul>
                  <For each={left().slice(1)}>
                    {(o) => (
                      <li>
                        <b>
                          <Rich text={o.title} />
                        </b>
                        <small class="muted">{props.milestone(o) ?? t("wt.origin")}</small>
                      </li>
                    )}
                  </For>
                </ul>
              </details>
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}

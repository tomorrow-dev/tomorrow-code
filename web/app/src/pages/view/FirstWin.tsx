import { createSignal, Show } from "solid-js";
import type { BacklogItem } from "../../gen/BacklogItem";
import { t } from "../../i18n";
import { href } from "../../router";
import "../onboarding/first-run.css";
import { Rich } from "../session/Rich";

const WEEK = 7 * 24 * 3600;
const seen = (id: string) => `tmrw.win.${id}`;
const shot = (item: BacklogItem, which: "before" | "after") =>
  `/api/backlog/proof?p=${encodeURIComponent(item.project)}&id=${encodeURIComponent(item.id)}&shot=${which}`;
const prNumber = (item: BacklogItem) =>
  /\/pull\/(\d+)/.exec(item.links.find((l) => l.kind === "pr")?.url ?? "")?.[1];

/**
 * On the home, the first thing tmrw changed in a project, said as a result: the captures before and after when the
 * change is visual, else the sentence it delivered with and a link to the readable diff. Put away once, for good.
 */
export default function FirstWin(props: { items: BacklogItem[] }) {
  const now = Date.now() / 1000;
  const [hidden, setHidden] = createSignal<string[]>([]);
  const gone = (id: string) => hidden().includes(id) || localStorage.getItem(seen(id)) !== null;
  const win = () =>
    props.items
      .filter(
        (i) =>
          (i.status === "done" || i.status === "test") &&
          i.proof &&
          (i.proof.before || i.proof.after || i.proof.summary) &&
          now - i.updated_at < WEEK &&
          !gone(i.id),
      )
      .sort((a, b) => b.updated_at - a.updated_at)[0];
  const hide = (id: string) => {
    localStorage.setItem(seen(id), "1");
    setHidden((h) => [...h, id]);
  };
  return (
    <Show when={win()}>
      {(item) => (
        <section class="card card-pad" aria-label={t("home.win_t")}>
          <h2>{t("home.win_t")}</h2>
          <p title={item().title}>
            <Rich text={item().proof?.summary ?? item().title} />
          </p>
          <Show when={item().proof?.before || item().proof?.after}>
            <div class="first-shots">
              <Show when={item().proof?.before}>
                <figure>
                  <img loading="lazy" alt={t("home.win_before")} src={shot(item(), "before")} />
                  <figcaption class="muted">{t("home.win_before")}</figcaption>
                </figure>
              </Show>
              <Show when={item().proof?.after}>
                <figure>
                  <img loading="lazy" alt={t("home.win_after")} src={shot(item(), "after")} />
                  <figcaption class="muted">{t("home.win_after")}</figcaption>
                </figure>
              </Show>
            </div>
          </Show>
          <div class="first-chips">
            <a
              class="btn sm"
              href={href(
                prNumber(item()) ? `/livraison?pr=${prNumber(item())}` : `/travail?item=${item().id}`,
                item().project,
              )}
            >
              {t("home.win_open")}
            </a>
            <button class="btn sm ghost" type="button" onClick={() => hide(item().id)}>
              {t("home.win_hide")}
            </button>
          </div>
        </section>
      )}
    </Show>
  );
}

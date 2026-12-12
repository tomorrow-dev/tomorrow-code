import { For, Show } from "solid-js";
import { send } from "../../data";
import type { TrustScreen } from "../../gen/TrustScreen";
import { t } from "../../i18n";

/** The trust screen before the first session of a folder: what it runs, or only what changed. */
export default function Trust(props: {
  screen: TrustScreen;
  onAnswer: (trust: boolean, project?: string) => void;
}) {
  const answer = async (trust: boolean) => {
    const noted = await send({ cmd: "answer_trust", folder: props.screen.folder, trust });
    props.onAnswer(trust && noted);
  };
  return (
    <section class="box" aria-labelledby="trust-title">
      <h2 id="trust-title">
        {t(props.screen.changed ? "session.trust.title_changed" : "session.trust.title")}
      </h2>
      <p>
        <code>{props.screen.folder}</code>
      </p>
      <Show when={!props.screen.changed}>
        <p>{t("session.trust.ask")}</p>
      </Show>
      <Show when={props.screen.home}>
        <p>{t("session.trust.home")}</p>
      </Show>
      <Show when={props.screen.offer}>
        {(offer) => (
          <div class="row">
            <button type="button" class="btn primary" onClick={() => props.onAnswer(false, offer()[0])}>
              {t("session.trust.offer", { project: offer()[1] })}
            </button>
          </div>
        )}
      </Show>
      <For each={props.screen.groups}>
        {(group) => (
          <div>
            <h3>{group.title}</h3>
            <ul>
              <For each={group.items}>
                {(item) => (
                  <li>
                    <code>{item.text}</code>
                    <Show when={item.change === "added"}> ({t("session.trust.added")})</Show>
                    <Show when={item.change === "removed"}> ({t("session.trust.removed")})</Show>
                  </li>
                )}
              </For>
            </ul>
            <small>{group.files.join(", ")}</small>
          </div>
        )}
      </For>
      <div class="row">
        <button type="button" class="btn primary" onClick={() => void answer(true)}>
          {t("session.trust.yes")}
        </button>
        <button type="button" class="btn" onClick={() => void answer(false)}>
          {t("session.trust.no")}
        </button>
      </div>
    </section>
  );
}

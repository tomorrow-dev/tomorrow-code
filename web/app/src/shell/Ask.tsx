import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { t } from "../i18n";
import { type AskRequest, asking } from "../ui";
import { Icon } from "./Icon";

function Dialog(props: { req: AskRequest }) {
  const [value, setValue] = createSignal(props.req.value);
  let root!: HTMLDivElement;
  const cancel = () => props.req.answer(null);
  const ok = () => props.req.answer(value().trim() || null);
  // Escape closes the question only: a panel behind it stays open.
  const keys = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    cancel();
  };
  onMount(() => {
    document.addEventListener("keydown", keys, true);
    const input = root.querySelector("input");
    input?.focus();
    input?.select();
  });
  onCleanup(() => document.removeEventListener("keydown", keys, true));
  return (
    <div class="scrim" ref={root} onClick={(e) => e.target === e.currentTarget && cancel()}>
      <div class="modal np" role="dialog" aria-label={props.req.title}>
        <div class="np-h">
          <b>{props.req.title}</b>
          <button class="btn ghost icon sm" type="button" title={t("ask.cancel")} onClick={cancel}>
            <Icon name="x" />
          </button>
        </div>
        <div class="np-b">
          <Show when={props.req.detail.length > 0}>
            <ul class="ask-detail">
              <For each={props.req.detail}>{(line) => <li class="mono">{line}</li>}</For>
            </ul>
          </Show>
          <Show
            when={props.req.choices.length > 0}
            fallback={
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  ok();
                }}
              >
                <input
                  class="input"
                  value={value()}
                  spellcheck={false}
                  onInput={(e) => setValue(e.currentTarget.value)}
                />
              </form>
            }
          >
            <div class="np-list">
              <For each={props.req.choices}>
                {(choice) => (
                  <button type="button" onClick={() => props.req.answer(choice)}>
                    <Icon name="layers" />
                    <span>{choice}</span>
                  </button>
                )}
              </For>
            </div>
          </Show>
        </div>
        <div class="np-f">
          <span class="sp" />
          <button class="btn ghost" type="button" onClick={cancel}>
            {t("ask.cancel")}
          </button>
          <Show when={props.req.choices.length === 0}>
            <button class="btn primary" type="button" onClick={ok}>
              {t("ask.ok")}
            </button>
          </Show>
        </div>
      </div>
    </div>
  );
}

/** The question the app asks in place of the browser's own `prompt`. */
export function Ask() {
  return <Show when={asking()}>{(req) => <Dialog req={req()} />}</Show>;
}

import { For, type JSX, onCleanup, onMount, Show } from "solid-js";
import { send } from "../../data";
import type { Effort } from "../../gen/Effort";
import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { modelPick, modelRows } from "../../models";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";

function Sheet(props: { title: string; onClose: () => void; children: JSX.Element }) {
  const keys = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));
  return (
    <div class="sheet-scrim">
      <div class="sheet" role="dialog" aria-label={props.title}>
        <div class="sheet-head">
          <code>{props.title}</code>
          <button
            class="btn ghost icon"
            type="button"
            title={t("session.close_preview")}
            onClick={props.onClose}
          >
            <Icon name="x" />
          </button>
        </div>
        {props.children}
      </div>
    </div>
  );
}

/** `/model`: the models of the provider, each with the efforts it takes, in one list. */
export function ModelSheet(props: { d: SessionDetail; onClose: () => void }) {
  const current = () => props.d.head.model;
  const pick = async (name: string, effort: Effort | "auto" | null) => {
    for (const command of modelPick(props.d.head.id, current(), name, effort)) await send(command);
    toast(t("session.t.model", { model: effort ? `${name} · ${effort}` : name }));
    props.onClose();
  };
  return (
    <Sheet title={t("session.model.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For each={modelRows(props.d.models, current())}>
          {(m) => (
            <li aria-current={m.name === current() ? "true" : undefined}>
              <button class="btn ghost" type="button" onClick={() => void pick(m.name, null)}>
                {m.name}
              </button>
              <Show when={m.efforts.length}>
                <span class="seg sm" role="group" aria-label={t("session.pill.effort")}>
                  <For each={["auto", ...m.efforts] as (Effort | "auto")[]}>
                    {(e) => (
                      <button type="button" onClick={() => void pick(m.name, e)}>
                        {e}
                      </button>
                    )}
                  </For>
                </span>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <div class="muted" style="padding:8px 16px">
        {props.d.head.account}
      </div>
    </Sheet>
  );
}

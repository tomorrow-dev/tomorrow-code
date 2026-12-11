import { Show } from "solid-js";
import { Icon } from "../shell/Icon";
import type { IconName } from "../shell/icons";
import "./ui.css";

/** An empty state: a grey icon, one sentence, one action. */
export function Empty(props: { icon: IconName; text: string; action?: { label: string; run: () => void } }) {
  return (
    <div class="ui-empty">
      <Icon name={props.icon} />
      <p>{props.text}</p>
      <Show when={props.action}>
        {(a) => (
          <button type="button" class="btn" onClick={() => a().run()}>
            {a().label}
          </button>
        )}
      </Show>
    </div>
  );
}

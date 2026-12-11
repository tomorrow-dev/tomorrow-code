import { createSignal, For, Show } from "solid-js";
import { Icon } from "../shell/Icon";
import { dismissable } from "../ui";
import "./ui.css";

export interface Choice {
  value: string;
  label: string;
}

/**
 * A styled select: a button with the chosen label, a list under it. Arrows move, Enter picks, Escape closes and gives
 * the focus back to the button. Replaces the native `<select>`.
 */
export function Select(props: {
  value: string;
  choices: Choice[];
  label: string;
  onPick: (value: string) => void;
  /** The list opens on the left edge of the button instead of the right. */
  start?: boolean;
}) {
  const [open, setOpen] = createSignal(false);
  const [hi, setHi] = createSignal(0);
  let root: HTMLDivElement | undefined;
  let button: HTMLButtonElement | undefined;
  const at = () =>
    Math.max(
      0,
      props.choices.findIndex((c) => c.value === props.value),
    );
  const show = (on: boolean) => {
    setOpen(on);
    if (on) setHi(at());
  };
  const pick = (i: number) => {
    const c = props.choices[i];
    show(false);
    button?.focus();
    if (c && c.value !== props.value) props.onPick(c.value);
  };
  dismissable(
    () => root,
    open,
    () => show(false),
  );
  const onKey = (e: KeyboardEvent) => {
    const n = props.choices.length;
    if (!open()) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        show(true);
      }
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setHi((i) => (i + (e.key === "ArrowDown" ? 1 : -1) + n) % n);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      pick(hi());
    } else if (e.key === "Tab") show(false);
  };
  return (
    <div class="ui-sel" ref={root} onKeyDown={onKey}>
      <button
        type="button"
        class="ui-sel-b"
        ref={button}
        aria-label={props.label}
        aria-haspopup="listbox"
        aria-expanded={open()}
        onClick={() => show(!open())}
      >
        <span>{props.choices[at()]?.label ?? ""}</span>
        <Icon name="down" />
      </button>
      <Show when={open()}>
        <div class="ui-sel-m" classList={{ start: props.start }} role="listbox" aria-label={props.label}>
          <For each={props.choices}>
            {(c, i) => (
              <div
                class="ui-sel-o"
                classList={{ hi: hi() === i() }}
                role="option"
                tabindex="-1"
                aria-selected={c.value === props.value}
                onMouseMove={() => setHi(i())}
                onClick={() => pick(i())}
              >
                <span>{c.label}</span>
                <Show when={c.value === props.value}>
                  <Icon name="check" />
                </Show>
              </div>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

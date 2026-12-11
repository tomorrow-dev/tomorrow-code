import { createEffect, createSignal, createUniqueId, type JSX, onCleanup, Show } from "solid-js";
import { t } from "../i18n";
import { Icon } from "../shell/Icon";
import "./panel.css";

const WIDTH_KEY = "tmrw.panel.width";
const MIN = 360;
const DEFAULT = 480;
const STEP = 16;

const clamp = (w: number) => Math.round(Math.max(MIN, Math.min(innerWidth * 0.6, w)));

function storedWidth(): number {
  const w = Number(localStorage.getItem(WIDTH_KEY));
  return w >= MIN ? w : DEFAULT;
}

const editable = (el: EventTarget | null) =>
  el instanceof HTMLElement && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));

/**
 * The detail panel on the right: a non-modal `<dialog>` over the page, which stays usable behind it. Escape closes
 * it, its left edge resizes it (360 px to 60 % of the window), and its width is kept on this device.
 * The address (`?item=`) is the caller's business.
 */
export function Panel(props: {
  open: boolean;
  onClose: () => void;
  title: JSX.Element;
  children: JSX.Element;
  onExpand?: () => void;
  /** The state, left of the header. */
  status?: JSX.Element;
  /** The identifier, after the state. */
  id?: string;
}) {
  let dialog: HTMLDialogElement | undefined;
  let before: Element | null = null;
  const titleId = createUniqueId();
  const [width, setWidth] = createSignal(storedWidth());
  const keep = (w: number) => {
    setWidth(clamp(w));
    localStorage.setItem(WIDTH_KEY, String(width()));
  };

  createEffect(() => {
    if (!dialog) return;
    if (props.open && !dialog.open) {
      before = document.activeElement;
      dialog.show();
    } else if (!props.open && dialog.open) {
      const inside = dialog.contains(document.activeElement);
      dialog.close();
      if (inside && before instanceof HTMLElement) before.focus();
    }
  });

  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || !props.open || e.defaultPrevented) return;
    if (editable(e.target) && !dialog?.contains(e.target as Node)) return;
    e.preventDefault();
    props.onClose();
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const drag = (e: PointerEvent) => {
    const grip = e.currentTarget as HTMLElement;
    grip.setPointerCapture(e.pointerId);
    e.preventDefault();
    const move = (m: PointerEvent) => setWidth(clamp(innerWidth - m.clientX));
    const up = () => {
      grip.removeEventListener("pointermove", move);
      keep(width());
    };
    grip.addEventListener("pointermove", move);
    grip.addEventListener("pointerup", up, { once: true });
  };

  return (
    <dialog
      ref={dialog}
      class="ui-panel"
      aria-labelledby={titleId}
      style={{ "--w": `${width()}px` }}
      onClose={() => props.open && props.onClose()}
    >
      <div
        class="ui-panel-grip"
        role="separator"
        aria-orientation="vertical"
        aria-label={t("panel.resize")}
        aria-valuenow={width()}
        aria-valuemin={MIN}
        tabindex="0"
        onPointerDown={drag}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft") keep(width() + STEP);
          else if (e.key === "ArrowRight") keep(width() - STEP);
        }}
      />
      <header class="ui-panel-head">
        {props.status}
        <Show when={props.id}>
          <span class="ui-panel-id">{props.id}</span>
        </Show>
        <span class="grow" />
        <Show when={props.onExpand}>
          <button
            type="button"
            class="btn ghost icon"
            title={t("panel.expand")}
            aria-label={t("panel.expand")}
            onClick={() => props.onExpand?.()}
          >
            <Icon name="ext" />
          </button>
        </Show>
        <button
          type="button"
          class="btn ghost icon"
          title={t("panel.close")}
          aria-label={t("panel.close")}
          onClick={() => props.onClose()}
        >
          <Icon name="x" />
        </button>
      </header>
      <div class="ui-panel-body">
        <h2 id={titleId}>{props.title}</h2>
        {props.children}
      </div>
    </dialog>
  );
}

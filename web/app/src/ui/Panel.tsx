import { createEffect, createSignal, createUniqueId, type JSX, onCleanup, Show } from "solid-js";
import { t } from "../i18n";
import { Icon } from "../shell/Icon";
import "./panel.css";

const WIDTH_KEY = "tmrw.panel.width";
const MIN = 360;
const DEFAULT = 480;
const STEP = 16;

/** The window width, which sets the widest the panel can be (60 %, never under the minimum). */
const [vw, setVw] = createSignal(innerWidth);
addEventListener("resize", () => setVw(innerWidth));
const max = () => Math.max(MIN, Math.round(vw() * 0.6));
const clamp = (w: number) => Math.round(Math.max(MIN, Math.min(max(), w)));

function storedWidth(): number {
  const w = Number(localStorage.getItem(WIDTH_KEY));
  return w >= MIN ? w : DEFAULT;
}

/** The width of the panels, one for all of them as this device keeps one. */
const [width, setWidth] = createSignal(storedWidth());
/** The width a panel takes on screen: a page that keeps its content beside it leaves that much room. */
export const panelWidth = (): number => clamp(width());

/** What can take the focus in the body of the panel. */
const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** The last element that took the focus: what opened a panel, even when the page took it out and back in since. */
let lastFocus: Element | null = null;
document.addEventListener("focusin", (e) => (lastFocus = e.target as Element), true);

const editable = (el: EventTarget | null) =>
  el instanceof HTMLElement && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));

/**
 * The detail panel on the right: a non-modal `<dialog>` over the page, which stays usable behind it. Escape closes
 * it, its left edge resizes it (360 px to 60 % of the window), and its width is kept on this device. Opened, it
 * puts the focus on its content (else on Close); closed, it gives it back to what opened it.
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
  /** The menu of the content, left of Expand and Close. */
  menu?: JSX.Element;
}) {
  let dialog: HTMLDialogElement | undefined;
  let body: HTMLDivElement | undefined;
  let closer: HTMLButtonElement | undefined;
  let before: Element | null = null;
  const titleId = createUniqueId();
  const keep = (w: number) => {
    setWidth(clamp(w));
    localStorage.setItem(WIDTH_KEY, String(width()));
  };

  createEffect(() => {
    if (!dialog) return;
    if (props.open && !dialog.open) {
      const active = document.activeElement;
      before =
        active && active !== document.body
          ? active
          : lastFocus && !dialog.contains(lastFocus)
            ? lastFocus
            : null;
      dialog.show();
      (body?.querySelector<HTMLElement>(FOCUSABLE) ?? closer)?.focus();
    } else if (!props.open && dialog.open) {
      // Its content may already be gone, and the focus with it, back on the body.
      const active = document.activeElement;
      const inside = !active || active === document.body || dialog.contains(active);
      dialog.close();
      if (inside && before instanceof HTMLElement && before.isConnected) before.focus();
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
        aria-valuenow={clamp(width())}
        aria-valuemin={MIN}
        aria-valuemax={max()}
        tabindex="0"
        onPointerDown={drag}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft") keep(clamp(width()) + STEP);
          else if (e.key === "ArrowRight") keep(clamp(width()) - STEP);
        }}
      />
      <header class="ui-panel-head">
        {props.status}
        <Show when={props.id}>
          <span class="ui-panel-id">{props.id}</span>
        </Show>
        <span class="grow" />
        {props.menu}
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
          ref={closer}
          type="button"
          class="btn ghost icon"
          title={t("panel.close")}
          aria-label={t("panel.close")}
          onClick={() => props.onClose()}
        >
          <Icon name="x" />
        </button>
      </header>
      <div class="ui-panel-body" ref={body}>
        <h2 id={titleId}>{props.title}</h2>
        {props.children}
      </div>
    </dialog>
  );
}

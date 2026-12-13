import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import "./ui.css";

/** One action of an object's menu (ADR 0024): the main one first, the destructive ones last. */
export type Act = {
  id: string;
  label: string;
  run: () => void;
  href?: string;
  danger?: boolean;
  keys?: string;
};

/**
 * The registry of actions (ADR 0024): the actions of the last object whose menu opened, which the palette offers
 * too, with the same labels, keys and effects.
 */
export const [lastActs, setLastActs] = createSignal<Act[]>([]);

/** The keys of a key press as an action names them: "Del", "Ctrl+C", "Shift+F10". */
export function keysOf(e: KeyboardEvent): string {
  const key = e.key === "Delete" ? "Del" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return [e.ctrlKey || e.metaKey ? "Ctrl" : "", e.altKey ? "Alt" : "", e.shiftKey ? "Shift" : "", key]
    .filter(Boolean)
    .join("+");
}

/**
 * The menu of an object, where the right click was, or a sheet from the bottom of the screen after a long press;
 * Escape and the arrows drive it.
 */
export function ActionMenu(props: {
  at: { x: number; y: number; sheet?: boolean };
  acts: Act[];
  close: () => void;
}) {
  let box: HTMLDivElement | undefined;
  const away = (e: Event) => {
    if (!box?.contains(e.target as Node)) props.close();
  };
  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      props.close();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const items = [...(box?.querySelectorAll("button") ?? [])];
      const i = items.indexOf(document.activeElement as HTMLButtonElement);
      items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    }
  };
  onMount(() => {
    setLastActs(props.acts);
    box?.querySelector("button")?.focus();
    document.addEventListener("pointerdown", away, true);
    document.addEventListener("keydown", key, true);
    window.addEventListener("blur", props.close);
    if (!props.at.sheet) window.addEventListener("resize", props.close);
    document.addEventListener("scroll", props.close, true);
  });
  onCleanup(() => {
    document.removeEventListener("pointerdown", away, true);
    document.removeEventListener("keydown", key, true);
    window.removeEventListener("blur", props.close);
    window.removeEventListener("resize", props.close);
    document.removeEventListener("scroll", props.close, true);
  });
  const ordered = () => [...props.acts.filter((a) => !a.danger), ...props.acts.filter((a) => a.danger)];
  return (
    <div
      ref={box}
      class="act-menu"
      classList={{ sheet: !!props.at.sheet }}
      role="menu"
      style={
        props.at.sheet
          ? undefined
          : {
              left: `${Math.min(props.at.x, innerWidth - 216)}px`,
              top: `${Math.min(props.at.y, innerHeight - 8 - props.acts.length * 32)}px`,
            }
      }
    >
      <For each={ordered()}>
        {(a) => (
          <button
            type="button"
            role="menuitem"
            classList={{ danger: !!a.danger }}
            onClick={() => {
              props.close();
              a.run();
            }}
          >
            <span>{a.label}</span>
            <Show when={a.keys}>
              <kbd>{a.keys}</kbd>
            </Show>
          </button>
        )}
      </For>
    </div>
  );
}

/**
 * The state of a list's menu and the handlers that open it on a line: right click, the menu key or Shift+F10 (the
 * event then has no place, the menu opens under the line), and a long press on touch, which opens a bottom sheet and
 * swallows the click of the finger lifted. Given the actions of a line, the keys they name run them while the focus is
 * in the line, out of a field: the shortcuts come from the same registry as the menu. On touch, swiping a line runs
 * one of its two first actions, the same ones that lead its menu: to the right the main one, to the left the next.
 */
export function useActionMenu<T>(actsOf?: (of: T) => Act[]) {
  const [menu, setMenu] = createSignal<{ of: T; x: number; y: number; sheet?: boolean } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pressed = false;
  const cancel = () => clearTimeout(timer);
  /** The finger lifted after a long press would click what it lies on and close the sheet it just opened. */
  const swallow = (e: Event) => {
    e.preventDefault();
    e.stopPropagation();
  };
  const lift = () => {
    cancel();
    if (!pressed) return;
    pressed = false;
    document.addEventListener("click", swallow, true);
    setTimeout(() => document.removeEventListener("click", swallow, true), 400);
  };
  let start: { x: number; y: number } | undefined;
  const on = (of: T) => ({
    onTouchStart: (e: TouchEvent) => {
      const t = e.touches[0];
      start = e.touches.length === 1 && t ? { x: t.clientX, y: t.clientY } : undefined;
    },
    onTouchEnd: (e: TouchEvent) => {
      const t = e.changedTouches[0];
      if (!start || !t || !actsOf || menu()) return;
      const dx = t.clientX - start.x;
      const dy = t.clientY - start.y;
      start = undefined;
      if (Math.abs(dx) < 80 || Math.abs(dx) < 2 * Math.abs(dy)) return;
      const act = actsOf(of).filter((a) => !a.danger)[dx > 0 ? 0 : 1];
      if (!act) return;
      e.preventDefault();
      act.run();
    },
    onContextMenu: (e: MouseEvent) => {
      e.preventDefault();
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      setMenu({ of, x: e.clientX || r.left + 48, y: e.clientY || r.bottom });
    },
    onPointerDown: (e: PointerEvent) => {
      if (e.pointerType !== "touch") return;
      const { clientX: x, clientY: y } = e;
      cancel();
      pressed = false;
      timer = setTimeout(() => {
        pressed = true;
        if (navigator.userActivation?.hasBeenActive) navigator.vibrate?.(10);
        setMenu({ of, x, y, sheet: true });
      }, 500);
    },
    onKeyDown: (e: KeyboardEvent) => {
      const el = e.target as HTMLElement;
      if (
        !actsOf ||
        e.defaultPrevented ||
        el.isContentEditable ||
        /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)
      )
        return;
      const pressed = keysOf(e);
      const act = actsOf(of).find((a) => a.keys === pressed);
      if (!act) return;
      e.preventDefault();
      act.run();
    },
    onPointerUp: lift,
    onPointerMove: cancel,
    onPointerCancel: cancel,
  });
  return { menu, close: () => setMenu(null), on };
}

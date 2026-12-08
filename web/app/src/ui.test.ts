import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { dismissable } from "./ui";

describe("dismissable", () => {
  it("closes a menu on Escape or a press outside, and only closes it", () => {
    const on = new Map<string, (e: Event) => void>();
    const doc = {
      addEventListener: (type: string, f: (e: Event) => void) => on.set(type, f),
      removeEventListener: (type: string) => on.delete(type),
    } as never;
    const inside = {};
    const root = { contains: (n: unknown) => n === inside } as unknown as Element;
    let open!: () => boolean;
    let setOpen!: (v: boolean) => void;
    const dispose = createRoot((dispose) => {
      [open, setOpen] = createSignal(true);
      dismissable(
        () => root,
        open,
        () => setOpen(false),
        doc,
      );
      return dispose;
    });
    const key = (k: string) => on.get("keydown")?.({ key: k, stopPropagation: () => {} } as never);
    const press = (target: unknown) => on.get("mousedown")?.({ target } as never);

    press(inside);
    key("Enter");
    expect(open()).toBe(true);
    key("Escape");
    expect(open()).toBe(false);
    setOpen(true);
    press({});
    expect(open()).toBe(false);
    dispose();
    expect(on.size).toBe(0);
  });
});

import { createEffect, createSignal, Show } from "solid-js";
import { t } from "../i18n";
import { toastNow } from "../ui";

/** How high the toast sits to stay above the composer at the bottom of the screen, if there is one. */
function above(): number {
  let lift = 0;
  for (const el of document.querySelectorAll(".cmp")) {
    const box = el.getBoundingClientRect();
    if (box.height > 0 && box.bottom > innerHeight - 120) lift = Math.max(lift, innerHeight - box.top + 12);
  }
  return lift;
}

export function Toasts() {
  const [lift, setLift] = createSignal(0);
  createEffect(() => {
    if (toastNow()) setLift(above());
  });
  return (
    <div
      class="toast"
      classList={{ error: !!toastNow()?.error }}
      id="toast"
      role={toastNow()?.error ? "alert" : "status"}
      hidden={!toastNow()}
      style={{ "--toast-lift": `${lift()}px` }}
    >
      <Show when={toastNow()}>
        {(item) => (
          <>
            <span class="toast-msg">{item().message}</span>
            <Show when={item().count > 1}>
              <span class="toast-n">×{item().count}</span>
            </Show>
            <Show when={item().undo}>
              <button type="button" onClick={() => item().undo?.()}>
                {item().undoLabel ?? t("toast.undo")}
              </button>
            </Show>
            <Show when={item().retry}>
              <button type="button" onClick={() => item().retry?.()}>
                {t("toast.retry")}
              </button>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}

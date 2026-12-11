import { createEffect, createSignal, on, onCleanup, Show } from "solid-js";
import { t } from "../i18n";
import { path } from "../router";

const STORAGE = "tmrw.tour";
const STEPS = ["bar", "you", "jump"] as const;

const seen = () => {
  try {
    localStorage.setItem(STORAGE, "done");
  } catch {}
};

/** First launch: three bubbles (the bar, what waits, the palette) on the home, seen once: shown, it is noted on the
 * device, and leaving the home closes it for good. */
export default function Tour() {
  const [step, setStep] = createSignal(0);
  const [open, setOpen] = createSignal(localStorage.getItem(STORAGE) !== "done" && path() === "/");
  const close = () => setOpen(false);
  createEffect(() => {
    if (open()) seen();
  });
  createEffect(on(path, (p) => p !== "/" && close(), { defer: true }));
  const onKey = (e: KeyboardEvent) => e.key === "Escape" && open() && close();
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));
  const last = () => step() === STEPS.length - 1;
  const name = () => STEPS[step()] ?? "bar";
  return (
    <Show when={open()}>
      <div class="tour" role="dialog" aria-label={t("tour.aria")} data-step={name()}>
        <b>{t(`tour.${name()}_title`)}</b>
        <p>{t(`tour.${name()}_body`)}</p>
        <div class="row-btns">
          <span class="muted">{`${step() + 1} / ${STEPS.length}`}</span>
          <span style="margin-left:auto" />
          <button class="btn sm ghost" type="button" onClick={close}>
            {t("tour.skip")}
          </button>
          <button
            class="btn sm primary"
            type="button"
            onClick={() => (last() ? close() : setStep(step() + 1))}
          >
            {last() ? t("tour.done") : t("tour.next")}
          </button>
        </div>
      </div>
    </Show>
  );
}

import { createSignal, Show } from "solid-js";
import { t } from "../i18n";
import { path } from "../router";

const STORAGE = "tmrw.tour";
const STEPS = ["home", "roadmap", "workshop"] as const;

/** First launch: three bubbles (Home, Roadmap, Atelier); seen once, kept on the device. */
export default function Tour() {
  const [step, setStep] = createSignal(0);
  const [open, setOpen] = createSignal(localStorage.getItem(STORAGE) !== "done");
  const close = () => {
    setOpen(false);
    try {
      localStorage.setItem(STORAGE, "done");
    } catch {}
  };
  const last = () => step() === STEPS.length - 1;
  const name = () => STEPS[step()] ?? "home";
  return (
    <Show when={open() && path() === "/"}>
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

import { createEffect, For, Show } from "solid-js";
import { t } from "../i18n";
import { Icon } from "../shell/Icon";
import {
  type Act,
  activityOpen,
  acts,
  closeActivity,
  dismiss,
  markOf,
  openActivity,
  retry,
  runningCount,
  undo,
} from "./store";

/** The tick, the spinner or the cross after the element an action changes: `<ActMark target="autonomy" />`. */
export function ActMark(props: { target: string }) {
  return (
    <Show when={markOf(props.target)}>
      {(state) => (
        <span
          class="act-mark"
          classList={{ run: state() === "running", bad: state() === "refused" }}
          role="img"
          aria-label={t(`act.${state()}` as const)}
        >
          <Icon name={state() === "done" ? "check" : state() === "refused" ? "alert" : "history"} />
        </span>
      )}
    </Show>
  );
}

const stateKey = (a: Act) => `act.${a.state}` as const;

function Line(props: { act: Act }) {
  const a = () => props.act;
  return (
    <li class="act-line" classList={{ bad: a().state === "refused" }} data-state={a().state}>
      <span class="act-ico" classList={{ run: a().state === "running" }}>
        <Icon
          name={
            a().state === "done"
              ? "check"
              : a().state === "refused"
                ? "alert"
                : a().state === "undone"
                  ? "undo"
                  : "history"
          }
        />
      </span>
      <span class="act-txt">
        <span class="act-label">{a().label}</span>
        <span class="act-state">
          {t(stateKey(a()))}
          <Show when={a().reason}>{` : ${a().reason}`}</Show>
        </span>
      </span>
      <span class="act-btns">
        <Show when={a().undoable}>
          <button type="button" class="act-btn" onClick={() => undo(a().id)}>
            {t("toast.undo")}
          </button>
        </Show>
        <Show when={a().fix}>
          {(fix) => (
            <button
              type="button"
              class="act-btn"
              onClick={() => {
                dismiss(a().id);
                fix().run();
              }}
            >
              {fix().label}
            </button>
          )}
        </Show>
        <Show when={a().state === "refused"}>
          <button type="button" class="act-btn" onClick={() => retry(a().id)}>
            {t("toast.retry")}
          </button>
          <button
            type="button"
            class="act-btn quiet"
            aria-label={t("act.dismiss")}
            onClick={() => dismiss(a().id)}
          >
            <Icon name="x" />
          </button>
        </Show>
      </span>
    </li>
  );
}

/**
 * The drawer « Activity », bottom right: a dot with the number of actions being sent, and the list of the latest actions
 * with their state. It opens by itself only for a refusal or an action that can be undone, without taking the focus.
 */
export function Activity() {
  let panel: HTMLElement | undefined;
  let before: HTMLElement | null = null;
  let userOpened = false;
  createEffect(() => {
    if (activityOpen()) {
      if (userOpened) panel?.focus();
    } else if (userOpened) {
      userOpened = false;
      before?.focus();
    }
  });
  const toggle = () => {
    if (activityOpen()) return closeActivity();
    before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    userOpened = true;
    openActivity();
  };
  const last = () => acts()[0];
  return (
    <>
      <p class="sr" role="status" aria-live="polite">
        <Show when={last()}>
          {(a) => `${a().label} : ${t(stateKey(a()))}${a().reason ? `. ${a().reason}` : ""}`}
        </Show>
      </p>
      <Show when={acts().length > 0 || activityOpen()}>
        <div class="act">
          <button
            type="button"
            class="act-dot"
            classList={{ busy: runningCount() > 0 }}
            aria-expanded={activityOpen()}
            aria-controls="activity-panel"
            aria-label={t("act.title")}
            title={`${t("act.title")} (Alt A)`}
            onClick={toggle}
          >
            <Icon name="history" />
            <Show when={runningCount() > 0}>
              <span class="act-n">{runningCount()}</span>
            </Show>
          </button>
          <section
            class="act-panel"
            id="activity-panel"
            ref={panel}
            tabindex="-1"
            aria-label={t("act.title")}
            hidden={!activityOpen()}
          >
            <header>
              <b>{t("act.title")}</b>
              <button type="button" class="act-btn quiet" aria-label={t("act.close")} onClick={closeActivity}>
                <Icon name="x" />
              </button>
            </header>
            <ul>
              <For each={acts()} fallback={<li class="act-none">{t("act.none")}</li>}>
                {(a) => <Line act={a} />}
              </For>
            </ul>
          </section>
        </div>
      </Show>
    </>
  );
}

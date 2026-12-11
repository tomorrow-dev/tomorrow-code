import { For, Show } from "solid-js";
import { t } from "../i18n";
import { Icon } from "../shell/Icon";
import { Empty } from "../ui/Empty";
import { Panel } from "../ui/Panel";
import "./history.css";
import { type Act, activityOpen, acts, closeActivity, dismiss, retry, saved, undo } from "./store";

function Line(props: { act: Act; live?: boolean }) {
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
          {t(`act.${a().state}` as const)}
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
        <Show when={props.live && a().state === "refused"}>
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

/** The history under the bell: the actions under way first, then the finished ones, newest first. */
export default function History() {
  const live = (a: Act) => acts().some((x) => x.id === a.id && x.at === a.at);
  const past = () =>
    saved()
      .filter((a) => !live(a))
      .reverse();
  return (
    <Panel open={activityOpen()} onClose={closeActivity} title={t("act.title")}>
      <Show when={acts().length + past().length > 0} fallback={<Empty icon="bell" text={t("act.none")} />}>
        <ul class="act-list">
          <For each={acts()}>{(a) => <Line act={a} live />}</For>
          <For each={past()}>{(a) => <Line act={a} />}</For>
        </ul>
      </Show>
    </Panel>
  );
}

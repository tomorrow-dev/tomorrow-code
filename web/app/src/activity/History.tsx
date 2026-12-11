import { For, Show } from "solid-js";
import { useNow } from "../doing/Agent";
import { fullDate, when } from "../format";
import type { DecidedForYou } from "../gen/DecidedForYou";
import type { Decision } from "../gen/Decision";
import { say, t } from "../i18n";
import { Rich } from "../pages/session/Rich";
import { Icon } from "../shell/Icon";
import { Empty } from "../ui/Empty";
import { Panel } from "../ui/Panel";
import { notices } from "./Activity";
import "./history.css";
import {
  type Act,
  activityOpen,
  acts,
  closeActivity,
  decided,
  dismiss,
  retry,
  saved,
  undo,
  undoDecided,
} from "./store";

function Decided(props: { d: DecidedForYou; now: number }) {
  return (
    <li class="act-line" data-state="decided">
      <span class="act-ico">
        <Icon name="wand" />
      </span>
      <span class="act-txt">
        <span class="act-label">
          <Rich text={say(props.d.title)} />
        </span>
        <span class="act-state">
          <Show when={props.d.chosen}>{(c) => `${say(c())} · `}</Show>
          <span title={fullDate(props.d.at)}>{when(props.d.at, props.now)}</span>
        </span>
      </span>
      <span class="act-btns">
        <button
          type="button"
          class="act-btn"
          title={t(props.d.inverse ? "act.undo_effect" : "act.undo_asks_hint")}
          onClick={() => void undoDecided(props.d)}
        >
          {t(props.d.inverse ? "toast.undo" : "act.undo_asks")}
        </button>
      </span>
    </li>
  );
}

function Notice(props: { d: Decision; now: number }) {
  const text = () => (props.d.detail.kind === "notice" ? props.d.detail.text : props.d.title);
  return (
    <li class="act-line" data-state="notice">
      <span class="act-ico">
        <Icon name="bell" />
      </span>
      <span class="act-txt">
        <span class="act-label">
          <Rich text={say(text())} />
        </span>
        <span class="act-state" title={fullDate(props.d.created_at)}>
          {when(props.d.created_at, props.now)}
        </span>
      </span>
    </li>
  );
}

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

/**
 * The history under the bell: what the delay decided for you, the informations of the daemon, then the actions
 * under way and the finished ones, newest first.
 */
export default function History() {
  const now = useNow();
  const live = (a: Act) => acts().some((x) => x.id === a.id && x.at === a.at);
  const past = () =>
    saved()
      .filter((a) => !live(a))
      .reverse();
  const told = () => [...notices()].sort((a, b) => b.created_at - a.created_at);
  const mine = () => acts().length + past().length;
  return (
    <Panel open={activityOpen()} onClose={closeActivity} title={t("act.title")}>
      <Show
        when={decided().length + told().length + mine() > 0}
        fallback={<Empty icon="bell" text={t("act.none")} />}
      >
        <Show when={decided().length > 0}>
          <section class="act-group">
            <h3 class="act-h">{t("act.decided")}</h3>
            <ul class="act-list">
              <For each={decided()}>{(d) => <Decided d={d} now={now()} />}</For>
            </ul>
          </section>
        </Show>
        <Show when={told().length > 0}>
          <section class="act-group">
            <h3 class="act-h">{t("act.notices")}</h3>
            <ul class="act-list">
              <For each={told()}>{(d) => <Notice d={d} now={now()} />}</For>
            </ul>
          </section>
        </Show>
        <Show when={mine() > 0}>
          <section class="act-group">
            <Show when={decided().length + told().length > 0}>
              <h3 class="act-h">{t("act.mine")}</h3>
            </Show>
            <ul class="act-list">
              <For each={acts()}>{(a) => <Line act={a} live />}</For>
              <For each={past()}>{(a) => <Line act={a} />}</For>
            </ul>
          </section>
        </Show>
      </Show>
    </Panel>
  );
}

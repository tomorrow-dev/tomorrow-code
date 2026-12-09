import { createSignal, For, Show } from "solid-js";
import { state } from "../../data";
import { decisionTitle, firstSentence, queue, resolve, SIMPLE_KINDS, short } from "../../decisions";
import { projectName } from "../../format";
import type { Decision } from "../../gen/Decision";
import { say, t } from "../../i18n";
import { Icon } from "../../shell/Icon";
import { onScreen, setOpenDecision } from "./openDecision";

const TITLE_MAX = 60;
const LINE_MAX = 120;

const hhmm = (secs: number): string =>
  new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" }).format(secs * 1000);

const dot = (id: string | null) => (
  <span class={`pdot p${state.projects.find((x) => x.id === id)?.color ?? 0}`} />
);

/** The decision card: the question, what changes if you say yes and if you don't, one button and « Other choice ». */
export function DecisionCard(props: { d: Decision }) {
  const d = () => props.d;
  const yes = () => firstSentence(say(d().why ?? d().context), LINE_MAX);
  const no = () => (d().if_no ? firstSentence(say(d().if_no ?? ""), LINE_MAX) : "");
  const go = () => {
    if (SIMPLE_KINDS.has(d().kind) && onScreen(d())) resolve([d()]);
    else setOpenDecision(d().id);
  };
  return (
    <article class="uy-card" data-id={d().id} aria-label={t("uy.title")}>
      <p class="uy-who">
        {dot(d().project)}
        <b>{d().project ? projectName(d().project as string) : t("drawer.all_projects")}</b>
        <span>{t("uy.since", { time: hhmm(d().created_at) })}</span>
      </p>
      <h3 title={decisionTitle(d())}>{short(decisionTitle(d()), TITLE_MAX)}</h3>
      <Show when={firstSentence(say(d().context), LINE_MAX)}>{(line) => <p class="uy-ctx">{line()}</p>}</Show>
      <div class="uy-cons">
        <Show when={yes()}>
          <div class="uy-yes">
            <b>
              <Icon name="check" /> {t("uy.if_yes")}
            </b>
            <p>{yes()}</p>
          </div>
        </Show>
        <Show when={no()}>
          <div class="uy-no">
            <b>
              <Icon name="x" /> {t("uy.if_no")}
            </b>
            <p>{no()}</p>
          </div>
        </Show>
      </div>
      <div class="uy-acts">
        <button class="btn primary" type="button" data-act onClick={go}>
          {short(say(d().action), 24)}
        </button>
        <button class="btn" type="button" onClick={() => setOpenDecision(d().id)}>
          {t("uy.other")}
        </button>
      </div>
    </article>
  );
}

/** « Up to you »: one card, the others folded under « N others waiting ». */
export function UpToYou() {
  const [open, setOpen] = createSignal(false);
  const first = () => queue()[0];
  const rest = () => queue().slice(1);
  return (
    <Show when={first()}>
      {(d) => (
        <section class="hm-sec uy" aria-label={t("uy.title")}>
          <h2>
            {t("uy.title")}
            <small>{t("uy.of", { n: queue().length })}</small>
          </h2>
          <DecisionCard d={d()} />
          <Show when={rest().length > 0}>
            <button class="uy-fold" type="button" aria-expanded={open()} onClick={() => setOpen(!open())}>
              <span>{t("uy.others", { n: rest().length })}</span>
              <Icon name="right" />
            </button>
            <Show when={open()}>
              <div class="uy-rest">
                <For each={rest().slice(0, 12)}>
                  {(x) => (
                    <button class="uy-line" type="button" onClick={() => setOpenDecision(x.id)}>
                      <span class="tx">
                        <b title={decisionTitle(x)}>{short(decisionTitle(x), TITLE_MAX)}</b>
                        <small>
                          {dot(x.project)}
                          {x.project ? projectName(x.project) : ""}
                        </small>
                      </span>
                      <span class="btn sm">{t("home.answer")}</span>
                    </button>
                  )}
                </For>
              </div>
            </Show>
          </Show>
        </section>
      )}
    </Show>
  );
}

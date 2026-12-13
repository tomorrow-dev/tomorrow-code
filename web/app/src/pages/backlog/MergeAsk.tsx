import { createSignal, Show } from "solid-js";
import { decisionTitle, resolve } from "../../decisions";
import type { Decision } from "../../gen/Decision";
import { say, t } from "../../i18n";
import { navigate } from "../../router";

type Merge = Extract<Decision["detail"], { kind: "merge" }>;

/** The detail of a merge request, `null` for any other decision. */
export const mergeOf = (d: Decision): Merge | null => (d.detail.kind === "merge" ? d.detail : null);

/**
 * A merge asked before the daemon tracked steps: a delivery that comes as a bare question. It reads as a merge
 * with what it has, nothing on the step, the proofs or the files.
 */
export const legacyMergeOf = (d: Decision): Merge | null =>
  d.kind === "delivery" && d.detail.kind === "question"
    ? {
        kind: "merge",
        session: "",
        summary: "",
        ticket: "",
        step: 0,
        steps: 0,
        deps: [],
        proved: 0,
        criteria: 0,
        files: [],
        base_dirty: [],
      }
    : null;

/** The merge of a decision, whether the daemon tracked its steps or not; `null` for any other decision. */
export const anyMergeOf = (d: Decision): Merge | null => mergeOf(d) ?? legacyMergeOf(d);

/**
 * A merge that waits for the person (spec 5 § 5 bis), readable in five seconds: what changes, which step of which
 * ticket, why it asks, the proofs of the card, the files; Fusionner, Ne pas fusionner (a short reason), Voir le diff.
 * `what` names the change when the request does not; `green` says whether the proofs hold: only then may the reason
 * of the daemon (« tout est vert… ») show. `onAnswer` takes the answer instead of sending it (a walk stages it).
 */
export function MergeAsk(props: {
  d: Decision;
  m: Merge;
  what?: string;
  green?: boolean;
  onAnswer?: (choice: string, note: string | null) => void;
}) {
  const [refusing, setRefusing] = createSignal(false);
  const [reason, setReason] = createSignal("");
  const [sent, setSent] = createSignal(false);
  const m = () => props.m;
  const legacy = () => m().step === 0 && m().criteria === 0 && m().files.length === 0 && !m().session;
  const green = () => props.green ?? (m().criteria > 0 && m().proved === m().criteria);
  /** The title « À toi » shows for the same request, so it reads as one wherever it is: the step it merges, or the
   * delivery of its ticket. */
  const heading = () =>
    m().ticket ? decisionTitle(props.d) : t("merge.title", { what: m().summary || props.what || "" });
  /** One answer only: a second click does nothing. */
  const answer = (choice: string, note: string | null = null) => {
    if (sent()) return;
    setSent(true);
    if (props.onAnswer) props.onAnswer(choice, note);
    else resolve([props.d], choice, note);
  };
  const files = () =>
    m()
      .files.map((f) => (f.added ? `${f.path} (+${f.added})` : f.path))
      .join(" · ");
  return (
    <section class="wi-decision merge-ask" aria-label={t("merge.aria")}>
      <header class="merge-head">
        <h3>{heading()}</h3>
        <Show when={m().ticket && m().summary}>
          <small class="muted">{m().summary}</small>
        </Show>
      </header>
      <Show when={green() && props.d.why}>{(why) => <p>{say(why())}</p>}</Show>
      <Show when={legacy()}>
        <p class="muted">{t("merge.legacy")}</p>
      </Show>
      <Show when={m().deps.length > 0}>
        <p>
          {t("merge.why_deps", { n: m().deps.length })}
          <br />
          <span class="mono">{m().deps.join(" · ")}</span>
        </p>
      </Show>
      <Show when={m().criteria > 0}>
        <p>{t("merge.proofs", { n: m().proved, of: m().criteria })}</p>
      </Show>
      <Show when={files()}>
        <p class="mono wk-clip">
          {t("merge.files")} {files()}
        </p>
      </Show>
      <Show when={m().base_dirty.length > 0}>
        <p>{t("merge.dirty", { files: m().base_dirty.join(", ") })}</p>
      </Show>
      <Show when={refusing()}>
        <input
          class="note"
          type="text"
          value={reason()}
          placeholder={t("merge.reason")}
          aria-label={t("merge.reason")}
          onInput={(e) => setReason(e.currentTarget.value)}
        />
      </Show>
      <div class="wi-acts">
        <Show
          when={refusing()}
          fallback={
            <Show
              when={m().base_dirty.length === 0}
              fallback={
                <>
                  <button
                    class="btn primary"
                    type="button"
                    disabled={sent()}
                    onClick={() => answer("commit_base")}
                  >
                    {t("merge.commit_base")}
                  </button>
                  <button class="btn" type="button" disabled={sent()} onClick={() => answer("stash_base")}>
                    {t("merge.stash_base")}
                  </button>
                </>
              }
            >
              <button class="btn primary" type="button" disabled={sent()} onClick={() => answer("merge")}>
                {t("merge.merge")}
              </button>
              <button class="btn" type="button" disabled={sent()} onClick={() => setRefusing(true)}>
                {t("merge.refuse_open")}
              </button>
            </Show>
          }
        >
          <button
            class="btn primary"
            type="button"
            disabled={sent() || reason().trim() === ""}
            onClick={() => answer("rework", reason().trim())}
          >
            {t("merge.refuse")}
          </button>
          <button class="btn" type="button" onClick={() => setRefusing(false)}>
            {t("decide.back")}
          </button>
        </Show>
        <Show when={m().session}>
          <button
            class="btn quiet"
            type="button"
            onClick={() =>
              navigate(`/session?s=${m().session}&diff=1`, {
                project: props.d.project,
              })
            }
          >
            {t("merge.diff")}
          </button>
        </Show>
      </div>
    </section>
  );
}

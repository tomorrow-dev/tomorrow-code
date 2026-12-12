import { createSignal, Show } from "solid-js";
import { resolve } from "../../decisions";
import type { Decision } from "../../gen/Decision";
import { t } from "../../i18n";
import { navigate } from "../../router";

type Merge = Extract<Decision["detail"], { kind: "merge" }>;

/** The detail of a merge request, `null` for any other decision. */
export const mergeOf = (d: Decision): Merge | null => (d.detail.kind === "merge" ? d.detail : null);

/**
 * A merge that waits for the person (spec 5 § 5 bis), readable in five seconds: what changes, which step of which
 * ticket, why it asks, the proofs of the card, the files; Fusionner, Ne pas fusionner (a short reason), Voir le diff.
 */
export function MergeAsk(props: { d: Decision; m: Merge }) {
  const [refusing, setRefusing] = createSignal(false);
  const [reason, setReason] = createSignal("");
  const m = () => props.m;
  const files = () =>
    m()
      .files.map((f) => (f.added ? `${f.path} (+${f.added})` : f.path))
      .join(" · ");
  return (
    <section class="wi-decision merge-ask" aria-label={t("merge.aria")}>
      <header class="merge-head">
        <h3>{t("merge.title", { what: m().summary || m().ticket })}</h3>
        <Show when={m().steps > 0}>
          <small class="muted">
            {t("merge.step", {
              ticket: m().ticket,
              n: m().step,
              of: m().steps,
            })}
          </small>
        </Show>
      </header>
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
            <>
              <button class="btn primary" type="button" onClick={() => resolve([props.d], "merge")}>
                {t("merge.merge")}
              </button>
              <button class="btn" type="button" onClick={() => setRefusing(true)}>
                {t("merge.refuse")}
              </button>
            </>
          }
        >
          <button
            class="btn primary"
            type="button"
            disabled={reason().trim() === ""}
            onClick={() => resolve([props.d], "rework", reason().trim())}
          >
            {t("merge.refuse")}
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

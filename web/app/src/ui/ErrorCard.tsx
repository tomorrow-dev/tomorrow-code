import { t } from "../i18n";

/**
 * What a page shows when a request it needs failed: the cause in plain words and « Réessayer », never a blank or a
 * silence. `what` names what could not be loaded ("The backlog"), `retry` loads it again; `title` says it otherwise.
 */
export function ErrorCard(props: { what?: string; title?: string; retry: () => void }) {
  return (
    <div class="card empty-big err-card" role="alert">
      <b>{props.title ?? t("err.title", { what: props.what ?? "" })}</b>
      <p>{t("err.cause")}</p>
      <div class="ob-acts">
        <button class="btn sm primary" type="button" onClick={props.retry}>
          {t("state.retry")}
        </button>
      </div>
    </div>
  );
}

import { t } from "../i18n";

/** A placeholder with the size of what will come: the page does not move when the data arrives. */
export function Skeleton(props: { width?: string; height?: string }) {
  return (
    <span class="skel" aria-hidden="true" style={{ width: props.width ?? "100%", height: props.height }} />
  );
}

/** The word a group of placeholders carries: a wait is never silent. */
export function SkeletonWord() {
  return <small class="skel-word">{t("state.loading")}…</small>;
}

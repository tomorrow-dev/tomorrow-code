import { t } from "../i18n";

export type Status = "you" | "run" | "test" | "block" | "done";

/** The state of a piece of work, in the one color of that state everywhere. */
export function Badge(props: { status: Status }) {
  return <span class={`sbadge ${props.status}`}>{t(`st.${props.status}`)}</span>;
}

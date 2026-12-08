import type { Status } from "./Badge";

/** A progress bar from 0 to 100, in the color of the state it belongs to. */
export function Progress(props: { pct: number; status?: Status; label: string }) {
  const pct = () => Math.max(0, Math.min(100, Math.round(props.pct)));
  return (
    <div
      class={`bar ${props.status === "done" || props.status === "run" ? props.status : ""}`}
      role="progressbar"
      aria-label={props.label}
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={pct()}
    >
      <i style={{ width: `${pct()}%` }} />
    </div>
  );
}

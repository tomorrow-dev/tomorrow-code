import type { JSX } from "solid-js";
import { Badge, type Status } from "./Badge";

/** One line of a list: a title that gives way, then what the line says on the right, then its state. */
export function Line(props: { title: string; status?: Status; children?: JSX.Element }) {
  return (
    <div class="line">
      <span class="grow">{props.title}</span>
      {props.children}
      {props.status ? <Badge status={props.status} /> : null}
    </div>
  );
}

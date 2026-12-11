import { type JSX, Show } from "solid-js";
import "./ui.css";

/** The head of a page: title and count on the left, the one main action on the right; under it, the bar of filter, views and sort. */
export function PageHeader(props: {
  title: string;
  count?: number | string;
  action?: JSX.Element;
  bar?: JSX.Element;
}) {
  return (
    <>
      <header class="ui-head">
        <h1>{props.title}</h1>
        <Show when={props.count !== undefined}>
          <span class="ui-head-count">{props.count}</span>
        </Show>
        <Show when={props.action}>
          <div class="ui-head-act">{props.action}</div>
        </Show>
      </header>
      <Show when={props.bar}>
        <div class="ui-bar">{props.bar}</div>
      </Show>
    </>
  );
}

import { type JSX, Show } from "solid-js";
import { MoreButton } from "./ActionMenu";
import "./ui.css";

/**
 * A dense 36 px line: state, a title that gives way, its badges, then the project and the meta in fixed columns so
 * they line up from one row to the next. The actions show on hover. The whole line opens `href` or runs `onOpen`.
 */
export function Row(props: {
  title: JSX.Element;
  status?: JSX.Element;
  /** Badges, right after the title. */
  children?: JSX.Element;
  project?: JSX.Element;
  meta?: JSX.Element;
  actions?: JSX.Element;
  href?: string;
  onOpen?: () => void;
  selected?: boolean;
  /** The handlers that open the line's action menu (`useActionMenu().on`). */
  menu?: JSX.HTMLAttributes<HTMLDivElement>;
  /** Opens the same menu under its "⋯" button. */
  onMore?: (el: HTMLElement) => void;
}) {
  return (
    <div class="ui-row" classList={{ on: props.selected }} {...props.menu}>
      {props.status}
      <Show
        when={props.href}
        fallback={
          <Show when={props.onOpen} fallback={<span class="ui-row-title">{props.title}</span>}>
            <button type="button" class="ui-row-title" onClick={() => props.onOpen?.()}>
              {props.title}
            </button>
          </Show>
        }
      >
        <a class="ui-row-title" href={props.href} aria-current={props.selected ? "true" : undefined}>
          {props.title}
        </a>
      </Show>
      {props.children}
      <Show when={props.actions || props.onMore}>
        <span class="ui-row-acts">
          {props.actions}
          <Show when={props.onMore}>{(more) => <MoreButton onOpen={more()} />}</Show>
        </span>
      </Show>
      <Show when={props.project !== undefined}>
        <span class="ui-row-proj">{props.project}</span>
      </Show>
      <Show when={props.meta !== undefined}>
        <span class="ui-row-meta">{props.meta}</span>
      </Show>
    </div>
  );
}

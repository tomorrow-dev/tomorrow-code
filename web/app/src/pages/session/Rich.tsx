import { For, type JSX } from "solid-js";
import { type Inline, parseInline } from "./md";
import { setPreviewPath } from "./previewState";

/** A link that opens a file in the preview. */
export function PathLink(props: { path: string; children: JSX.Element }) {
  return (
    <a
      href={`#${props.path}`}
      class="path"
      onClick={(e) => {
        e.preventDefault();
        setPreviewPath(props.path);
      }}
    >
      {props.children}
    </a>
  );
}

export function Spans(props: { c: Inline[] }) {
  return <For each={props.c}>{(x) => <Span x={x} />}</For>;
}

function Span(props: { x: Inline }): JSX.Element {
  const x = props.x;
  switch (x.t) {
    case "text":
      return x.v;
    case "strong":
      return (
        <strong>
          <Spans c={x.c} />
        </strong>
      );
    case "em":
      return (
        <em>
          <Spans c={x.c} />
        </em>
      );
    case "del":
      return (
        <del>
          <Spans c={x.c} />
        </del>
      );
    case "br":
      return <br />;
    case "code":
      return x.path ? (
        <PathLink path={x.path}>
          <code>{x.v}</code>
        </PathLink>
      ) : (
        <code>{x.v}</code>
      );
    case "link":
      return x.path ? (
        <PathLink path={x.path}>
          <Spans c={x.c} />
        </PathLink>
      ) : (
        <a href={x.href} target="_blank" rel="noopener noreferrer">
          <Spans c={x.c} />
        </a>
      );
  }
}

/** One line of Markdown: bold, italic, code and links; a `code` span that is a file path opens its preview. */
export function Rich(props: { text: string }) {
  return <Spans c={parseInline(props.text)} />;
}

import { createEffect, createMemo, createSignal, For, type JSX, Show } from "solid-js";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { createParser, type Inline, type Item, type Node } from "./md";
import { PathLink } from "./Rich";

function Spans(props: { c: Inline[] }) {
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

type Lit = { v: string; spans: [string, string][] };
/** The last highlighting done: a block that streams is built again at each piece and starts from it. */
let last: Lit | null = null;

/**
 * A fenced block, highlighted by lezer once its grammar has loaded; plain text until then. While the
 * block streams, the last highlighting stays on screen, the new tail in plain text, until the next pass.
 */
function Code(props: { lang: string; v: string }) {
  const [done, setDone] = createSignal<Lit | null>(last);
  createEffect(() => {
    const v = props.v;
    const lang = props.lang;
    void import("./highlight")
      .then((m) => m.highlight(v, lang))
      .then((spans) => {
        // A pass that finishes behind the stream still shows: its text is the start of the block.
        if (lang !== props.lang || !props.v.startsWith(v) || (done()?.v.length ?? -1) > v.length) return;
        setDone((last = spans && { v, spans }));
      });
  });
  const shown = () => {
    const d = done();
    return d && props.v.startsWith(d.v) ? { spans: d.spans, tail: props.v.slice(d.v.length) } : null;
  };
  return (
    <div class="md-code-w">
      <button
        class="md-copy"
        type="button"
        onClick={() =>
          void navigator.clipboard?.writeText(props.v).then(() => toast(t("session.insp.copied")))
        }
      >
        {t("session.copy")}
      </button>
      <pre class="md-code">
        <code>
          <Show when={shown()} fallback={props.v}>
            {(s) => (
              <>
                <For each={s().spans}>{([text, cls]) => (cls ? <span class={cls}>{text}</span> : text)}</For>
                {s().tail}
              </>
            )}
          </Show>
        </code>
      </pre>
    </div>
  );
}

function ListItem(props: { it: Item }) {
  return (
    <li classList={{ task: props.it.task }}>
      <Show when={props.it.task}>
        <input type="checkbox" checked={props.it.checked} disabled />
      </Show>
      <Blocks nodes={props.it.c} />
    </li>
  );
}

function Blocks(props: { nodes: Node[] }) {
  return <For each={props.nodes}>{(n) => <BlockNode n={n} />}</For>;
}

function BlockNode(props: { n: Node }): JSX.Element {
  const n = props.n;
  switch (n.t) {
    case "p":
      return (
        <p>
          <Spans c={n.c} />
        </p>
      );
    case "h":
      return n.level <= 1 ? (
        <h2 class="md-h1">
          <Spans c={n.c} />
        </h2>
      ) : n.level === 2 ? (
        <h3 class="md-h2">
          <Spans c={n.c} />
        </h3>
      ) : (
        <h4 class="md-h3">
          <Spans c={n.c} />
        </h4>
      );
    case "list": {
      const items = <For each={n.items}>{(it) => <ListItem it={it} />}</For>;
      return n.ordered ? <ol start={n.start}>{items}</ol> : <ul>{items}</ul>;
    }
    case "code":
      return <Code lang={n.lang} v={n.v} />;
    case "quote":
      return (
        <blockquote>
          <Blocks nodes={n.c} />
        </blockquote>
      );
    case "hr":
      return <hr />;
    case "table":
      return (
        <div class="md-table">
          <table>
            <thead>
              <tr>
                <For each={n.head}>
                  {(c, i) => (
                    <th style={{ "text-align": n.align[i()] ?? undefined }}>
                      <Spans c={c} />
                    </th>
                  )}
                </For>
              </tr>
            </thead>
            <tbody>
              <For each={n.rows}>
                {(r) => (
                  <tr>
                    <For each={r}>
                      {(c, i) => (
                        <td style={{ "text-align": n.align[i()] ?? undefined }}>
                          <Spans c={c} />
                        </td>
                      )}
                    </For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
      );
  }
}

/** Markdown (an answer, a plan) rendered from plain data; `code` spans and path links open their file. */
export function Markdown(props: { text: string; class?: string }) {
  const parse = createParser();
  const nodes = createMemo<Node[]>((prev) => share(prev, parse(props.text)), []);
  return (
    <div class={`md ${props.class ?? ""}`}>
      <Blocks nodes={nodes()} />
    </div>
  );
}

/** `next` with the parts equal to `prev` taken from `prev`, so that a new parse only touches what changed. */
function share<T>(prev: unknown, next: T): T {
  if (
    prev === next ||
    typeof next !== "object" ||
    next === null ||
    typeof prev !== "object" ||
    prev === null ||
    Array.isArray(prev) !== Array.isArray(next)
  )
    return next;
  const was = prev as Record<string, unknown>;
  const out: Record<string, unknown> = Array.isArray(next) ? ([] as never) : {};
  let same = Object.keys(was).length === Object.keys(next).length;
  for (const [k, v] of Object.entries(next)) {
    out[k] = share(was[k], v);
    same &&= out[k] === was[k];
  }
  return (same ? prev : out) as T;
}

import {
  type Accessor,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  Show,
  useContext,
} from "solid-js";
import { languageOfPath } from "../../core/languages";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { createParser, type Item, type Node } from "./md";
import "./markdown.css";
import { Spans } from "./Rich";

type Lit = { v: string; spans: [string, string][] };
type Toked = [string, string][];

/** A line of code: its highlighted spans once they are there, else its plain text. */
export function Toks(props: { spans: Toked | null | undefined; text: string }) {
  return (
    <Show when={props.spans} fallback={props.text}>
      {(s) => <For each={s()}>{([text, cls]) => (cls ? <span class={cls}>{text}</span> : text)}</For>}
    </Show>
  );
}

/**
 * The lines of a file's code highlighted for the language of its path, once the grammar has loaded; null until then,
 * for a file no grammar knows, or while `lines` gives null (not shown yet).
 */
export function litLines(path: () => string, lines: () => string[] | null): Accessor<Toked[] | null> {
  const [lit, setLit] = createSignal<Toked[] | null>(null);
  let pass = 0;
  createEffect(() => {
    const lang = languageOfPath(path());
    const code = lines();
    const mine = ++pass;
    setLit(null);
    if (!lang || !code) return;
    void import("./highlight")
      .then((m) => m.highlightLines(code.join("\n"), lang.name))
      .then((spans) => mine === pass && setLit(spans));
  });
  return lit;
}
/** The last highlighting done: a block that streams is built again at each piece and starts from it. */
let last: Lit | null = null;

/**
 * A fenced block, highlighted by lezer once its grammar has loaded; plain text until then. While the
 * block streams, the last highlighting stays on screen, the new tail in plain text, until the next pass.
 */
/** The actions of a block of code (ADR 0024): copy it. */
const snippetActs = defineActions("snippet", (v: string): Act[] => [
  {
    id: "copy",
    label: t("act.copy"),
    icon: "clip",
    run: () => void navigator.clipboard?.writeText(v).then(() => toast(t("act.copied"))),
  },
]);

function Code(props: { lang: string; v: string }) {
  const menu = useActionMenu<string>(snippetActs);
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
    <div class="md-code-w" {...menu.on(props.v)}>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={snippetActs(m().of)} close={menu.close} />}
      </Show>
      <button
        class="md-copy"
        type="button"
        onClick={() => void navigator.clipboard?.writeText(props.v).then(() => toast(t("act.copied")))}
      >
        {t("act.copy")}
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
        <input name="task" type="checkbox" checked={props.it.checked} disabled />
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
    case "h": {
      const top = useContext(Top);
      const look = n.level <= 1 ? "md-h1" : n.level === 2 ? "md-h2" : "md-h3";
      const rank = () => n.level - top();
      return (
        <Show
          when={rank() > 0}
          fallback={
            <h2 class={look}>
              <Spans c={n.c} />
            </h2>
          }
        >
          <Show
            when={rank() > 1}
            fallback={
              <h3 class={look}>
                <Spans c={n.c} />
              </h3>
            }
          >
            <h4 class={look}>
              <Spans c={n.c} />
            </h4>
          </Show>
        </Show>
      );
    }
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

/**
 * The level of the first-rank headings of a text: they become `h2` under the `h1` of the page, the others follow, so
 * that a text which starts at `##` never skips a level for a screen reader. The look stays the one of the written level.
 */
const Top = createContext<() => number>(() => 1);

/** Markdown (an answer, a plan) rendered from plain data; `code` spans and path links open their file. */
export function Markdown(props: { text: string; class?: string }) {
  const parse = createParser();
  const nodes = createMemo<Node[]>((prev) => share(prev, parse(props.text)), []);
  const top = createMemo(() =>
    nodes().reduce((min, n) => (n.t === "h" && n.level < min ? n.level : min), Number.POSITIVE_INFINITY),
  );
  return (
    <div class={`md ${props.class ?? ""}`}>
      <Top.Provider value={top}>
        <Blocks nodes={nodes()} />
      </Top.Provider>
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

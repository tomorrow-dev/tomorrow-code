import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
  redo,
  redoDepth,
  selectAll,
  undo,
  undoDepth,
} from "@codemirror/commands";
import { HighlightStyle, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { drawSelection, EditorView, highlightActiveLineGutter, keymap, lineNumbers } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { createEffect, onCleanup, onMount, Show } from "solid-js";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import type { Buffer } from "./workspace";

const style = HighlightStyle.define([
  {
    tag: [tags.comment, tags.docComment],
    color: "var(--syn-comment)",
    fontStyle: "italic",
  },
  {
    tag: [tags.string, tags.special(tags.string), tags.regexp, tags.escape, tags.monospace],
    color: "var(--syn-string)",
  },
  {
    tag: [tags.keyword, tags.controlKeyword, tags.definitionKeyword, tags.modifier],
    color: "var(--strong)",
    fontWeight: "600",
  },
  {
    tag: [tags.typeName, tags.className, tags.namespace, tags.tagName],
    color: "var(--syn-type)",
  },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: "var(--syn-number)" },
  { tag: [tags.meta, tags.annotation], color: "var(--syn-comment)" },
  {
    tag: [tags.heading, tags.strong],
    color: "var(--strong)",
    fontWeight: "600",
  },
  { tag: tags.emphasis, fontStyle: "italic" },
  {
    tag: [
      tags.function(tags.variableName),
      tags.function(tags.propertyName),
      tags.macroName,
      tags.attributeName,
    ],
    color: "var(--syn-fn)",
  },
  { tag: [tags.link, tags.url], color: "var(--syn-type)", textDecoration: "underline" },
  { tag: tags.inserted, color: "var(--ok)" },
  { tag: [tags.deleted, tags.invalid], color: "var(--bad)" },
]);

/** A language is its own chunk: the editor loads fast, the grammar of the open file follows. */
const LANGUAGES: Record<string, () => Promise<Extension>> = {
  rust: async () => (await import("@codemirror/lang-rust")).rust(),
  markdown: async () => (await import("@codemirror/lang-markdown")).markdown(),
  json: async () => (await import("@codemirror/lang-json")).json(),
  typescript: async () =>
    (await import("@codemirror/lang-javascript")).javascript({
      typescript: true,
      jsx: true,
    }),
};

const copy = (text: string) =>
  void navigator.clipboard?.writeText(text).then(() => toast(t("session.insp.copied")));

/** The actions of the code where the menu opened (ADR 0024): only those the editor's state allows. */
const actionsOf = defineActions("code", (view: EditorView, path: string, save: () => void): Act[] => {
  const s = view.state;
  const sel = s.selection.main;
  const out: Act[] = [];
  if (!sel.empty)
    out.push({
      id: "copy",
      label: t("code.e.copy"),
      keys: "Ctrl+C",
      run: () => copy(s.sliceDoc(sel.from, sel.to)),
    });
  out.push({
    id: "ref",
    label: t("code.e.ref"),
    run: () => copy(`${path}:${s.doc.lineAt(sel.head).number}`),
  });
  out.push({
    id: "all",
    label: t("code.e.all"),
    keys: "Ctrl+A",
    run: () => selectAll(view),
  });
  if (undoDepth(s) > 0)
    out.push({
      id: "undo",
      label: t("code.e.undo"),
      keys: "Ctrl+Z",
      run: () => undo(view),
    });
  if (redoDepth(s) > 0)
    out.push({
      id: "redo",
      label: t("code.e.redo"),
      keys: "Ctrl+Y",
      run: () => redo(view),
    });
  out.push({ id: "save", label: t("code.e.save"), keys: "Ctrl+S", run: save });
  return out;
});

export default function Editor(props: {
  path: string;
  buffer: Buffer;
  at: { path: string; line: number } | null;
  onChange: (text: string) => void;
  onSave: () => void;
  onCursor: (line: number, col: number) => void;
}) {
  let host!: HTMLDivElement;
  let view: EditorView | undefined;
  const language = new Compartment();
  const menu = useActionMenu<null>();

  onMount(() => {
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: props.buffer.text,
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          drawSelection(),
          history(),
          indentUnit.of("    "),
          syntaxHighlighting(style),
          language.of([]),
          keymap.of([
            {
              key: "Mod-s",
              preventDefault: true,
              run: () => (props.onSave(), true),
            },
            indentWithTab,
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          EditorView.contentAttributes.of({
            "aria-label": props.path,
            spellcheck: "false",
            autocapitalize: "off",
          }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) props.onChange(u.state.doc.toString());
            if (u.docChanged || u.selectionSet) {
              const head = u.state.selection.main.head;
              const l = u.state.doc.lineAt(head);
              props.onCursor(l.number, head - l.from + 1);
            }
          }),
        ],
      }),
    });
    props.onCursor(1, 1);
    void LANGUAGES[props.buffer.language]?.().then((ext) =>
      view?.dispatch({ effects: language.reconfigure(ext) }),
    );
  });
  createEffect(() => {
    const at = props.at;
    if (!view || !at) return;
    const l = view.state.doc.line(Math.min(at.line, view.state.doc.lines));
    view.dispatch({
      selection: { anchor: l.from },
      effects: EditorView.scrollIntoView(l.from, { y: "center" }),
    });
    view.focus();
  });
  onCleanup(() => view?.destroy());

  return (
    <>
      <div class="ed" ref={host} {...menu.on(null)} />
      <Show when={view && menu.menu()}>
        {(m) => (
          <ActionMenu
            at={m()}
            acts={view ? actionsOf(view, props.path, props.onSave) : []}
            close={() => (menu.close(), view?.focus())}
          />
        )}
      </Show>
    </>
  );
}
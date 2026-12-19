import { createMemo, createSignal, For, Show } from "solid-js";
import { send } from "../../data";
import type { DiffLine } from "../../gen/DiffLine";
import type { DiffScope } from "../../gen/DiffScope";
import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { Panel } from "../../ui/Panel";
import { litLines, Toks } from "./Markdown";
import type { DiffAsk } from "./previewState";
import { editPath } from "./Step";

type Row = { kind: "a" | "d" | "c"; text: string; old: number | null; new: number | null };
type Hunk = { head: string; rows: Row[] };
export type DiffFile = { path: string; added: number; removed: number; hunks: Hunk[] };

/** The lines of a hunk numbered from its `@@ -a,b +c,d @@` header; each text keeps its marker in first place. */
function hunk(head: string, lines: { kind: DiffLine["kind"]; text: string }[]): Hunk {
  const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(head);
  let old = Number(m?.[1] ?? 1);
  let now = Number(m?.[2] ?? 1);
  const rows = lines.map((l): Row => {
    const text = l.text.slice(1);
    if (l.kind === "added") return { kind: "a", text, old: null, new: now++ };
    if (l.kind === "removed") return { kind: "d", text, old: old++, new: null };
    return { kind: "c", text, old: old++, new: now++ };
  });
  return { head: head.replace(/^@@[^@]*@@\s*/, ""), rows };
}

/** The files the edits of the session changed, in the order they were first changed, with their hunks. */
export function filesOfSteps(d: SessionDetail): DiffFile[] {
  const out = new Map<string, DiffFile>();
  for (const turn of d.turns)
    for (const b of turn.blocks) {
      if (b.block !== "step" || b.step.kind !== "edit") continue;
      const path = editPath(b.step);
      const file = out.get(path) ?? { path, added: 0, removed: 0, hunks: [] };
      file.added += b.step.added ?? 0;
      file.removed += b.step.removed ?? 0;
      for (const p of b.step.body) if (p.part === "diff") file.hunks.push(hunk(p.hunk, p.lines));
      out.set(path, file);
    }
  return [...out.values()];
}

/** A unified diff (`git diff`) cut into its files and hunks. */
export function filesOfPatch(patch: string): DiffFile[] {
  const files: DiffFile[] = [];
  let file: DiffFile | null = null;
  let lines: { kind: DiffLine["kind"]; text: string }[] = [];
  let head = "";
  const close = () => {
    if (file && head) file.hunks.push(hunk(head, lines));
    head = "";
    lines = [];
  };
  for (const line of patch.split("\n")) {
    if (line.startsWith("diff --git ")) {
      close();
      file = { path: line.replace(/^diff --git a\/.* b\//, ""), added: 0, removed: 0, hunks: [] };
      files.push(file);
    } else if (!file || line.startsWith("+++ ") || line.startsWith("--- ")) continue;
    else if (line.startsWith("@@")) {
      close();
      head = line;
    } else if (head && line.startsWith("+")) {
      file.added++;
      lines.push({ kind: "added", text: line });
    } else if (head && line.startsWith("-")) {
      file.removed++;
      lines.push({ kind: "removed", text: line });
    } else if (head && line.startsWith(" ")) lines.push({ kind: "context", text: line });
  }
  close();
  return files;
}

const MARK = { a: "+", d: "−", c: "" } as const;

/** Side by side: a run of removed then added lines faces each other row by row. */
function sides(rows: Row[]): [Row | null, Row | null][] {
  const out: [Row | null, Row | null][] = [];
  for (let k = 0; k < rows.length; ) {
    const row = rows[k] as Row;
    if (row.kind === "c") {
      out.push([row, row]);
      k++;
      continue;
    }
    const d: Row[] = [];
    const a: Row[] = [];
    while (rows[k]?.kind === "d") d.push(rows[k++] as Row);
    while (rows[k]?.kind === "a") a.push(rows[k++] as Row);
    for (let m = 0; m < Math.max(d.length, a.length); m++) out.push([d[m] ?? null, a[m] ?? null]);
  }
  return out;
}

type Lit = (row: Row | null, side: "old" | "new") => [string, string][] | undefined;

/** The rows of a hunk highlighted for the language of `path`: the old side (context and removed lines) and the new
 * side (context and added lines) each parsed whole, so that a string or a comment over several lines stays one. */
function litHunk(path: () => string, rows: Row[]): Lit {
  const old = rows.filter((r) => r.kind !== "a");
  const now = rows.filter((r) => r.kind !== "d");
  const at = (list: Row[]) => new Map(list.map((r, i) => [r, i]));
  const [oldAt, nowAt] = [at(old), at(now)];
  const oldLit = litLines(path, () => old.map((r) => r.text));
  const nowLit = litLines(path, () => now.map((r) => r.text));
  return (row, side) => {
    if (!row) return undefined;
    const fromOld = row.kind === "d" || (row.kind === "c" && side === "old");
    return fromOld ? oldLit()?.[oldAt.get(row) ?? -1] : nowLit()?.[nowAt.get(row) ?? -1];
  };
}

/** A line number, its marker and its text; an empty cell faces a line the other side does not have. */
function Cell(props: { row: Row | null; side: "old" | "new"; lit: Lit }) {
  const kind = () => props.row?.kind ?? "e";
  return (
    <>
      <span class={`dp-n ${kind()}`}>{props.row?.[props.side] ?? ""}</span>
      <span class={`dp-m ${kind()}`}>{props.row ? MARK[props.row.kind] : ""}</span>
      <span class={`dp-t ${kind()}`}>
        <Toks spans={props.lit(props.row, props.side)} text={props.row?.text ?? ""} />
      </span>
    </>
  );
}

/**
 * The changes of the session in the panel on the right: the files, then the one picked, unified or side by side,
 * numbered. From an edit of the feed, the edits of the session; from `/diff` or the header, what git says once it
 * answered (the edits until then).
 */
export function DiffPanel(props: { d: SessionDetail; ask: DiffAsk; onClose: () => void }) {
  const [split, setSplit] = createSignal(false);
  const [picked, setPicked] = createSignal<string | null>(null);
  const [scope, setScope] = createSignal<DiffScope>(props.ask.from === "git" ? props.ask.scope : "session");
  const fromGit = () => props.ask.from === "git" && props.d.diff?.scope === scope() && !props.d.diff.error;
  const files = createMemo(() =>
    fromGit() ? filesOfPatch(props.d.diff?.patch ?? "") : filesOfSteps(props.d),
  );
  const path = () => picked() ?? (props.ask.from === "steps" ? props.ask.path : null);
  const file = () => files().find((f) => f.path === path()) ?? files()[0];
  const scopeTo = (s: DiffScope) => {
    setScope(s);
    void send({ cmd: "session", session: props.d.head.id, command: { type: "diff", scope: s } });
  };
  return (
    <Panel open onClose={props.onClose} title={t("session.diff.title")}>
      <div class="dp-tools">
        <Show when={props.ask.from === "git"}>
          <div class="seg sm" role="group" aria-label={t("session.diff.title")}>
            <button type="button" aria-pressed={scope() === "last_turn"} onClick={() => scopeTo("last_turn")}>
              {t("session.diff.last")}
            </button>
            <button type="button" aria-pressed={scope() === "session"} onClick={() => scopeTo("session")}>
              {t("session.diff.session")}
            </button>
          </div>
        </Show>
        <span class="grow" />
        <div class="seg sm" role="group" aria-label={t("session.diff_view")}>
          <button type="button" aria-pressed={!split()} onClick={() => setSplit(false)}>
            {t("session.diff_unified")}
          </button>
          <button type="button" aria-pressed={split()} onClick={() => setSplit(true)}>
            {t("session.diff_split")}
          </button>
        </div>
      </div>
      <Show when={files().length > 0} fallback={<p class="muted">{t("session.diff.none")}</p>}>
        <div class="dp-files">
          <For each={files()}>
            {(f) => (
              <button
                type="button"
                aria-current={f.path === file()?.path ? "true" : undefined}
                onClick={() => setPicked(f.path)}
              >
                <span class="dp-path">{f.path}</span>
                <Show when={f.added}>
                  <span class="plus">+{f.added}</span>
                </Show>
                <Show when={f.removed}>
                  <span class="minus">−{f.removed}</span>
                </Show>
              </button>
            )}
          </For>
        </div>
        <Show when={file()}>
          {(f) => (
            <For each={f().hunks} fallback={<p class="muted">{t("session.diff.no_detail")}</p>}>
              {(h) => {
                const lit = litHunk(() => f().path, h.rows);
                return (
                  <div class="dp-hunk" classList={{ "dp-split": split() }}>
                    <Show when={h.head}>
                      <div class="dp-head">{h.head}</div>
                    </Show>
                    <Show
                      when={split()}
                      fallback={
                        <For each={h.rows}>
                          {(r) => (
                            <>
                              <span class={`dp-n ${r.kind}`}>{r.old ?? ""}</span>
                              <Cell row={r} side="new" lit={lit} />
                            </>
                          )}
                        </For>
                      }
                    >
                      <For each={sides(h.rows)}>
                        {([l, r]) => (
                          <>
                            <Cell row={l} side="old" lit={lit} />
                            <Cell row={r} side="new" lit={lit} />
                          </>
                        )}
                      </For>
                    </Show>
                  </div>
                );
              }}
            </For>
          )}
        </Show>
      </Show>
    </Panel>
  );
}

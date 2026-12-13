import { createEffect, createSignal, For, Index, onCleanup, Show } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { send, state } from "../../data";
import type { FileHits } from "../../gen/FileHits";
import type { GitMark } from "../../gen/GitMark";
import type { GitState } from "../../gen/GitState";
import type { TreeEntry } from "../../gen/TreeEntry";
import { t } from "../../i18n";
import { http, inFlight } from "../../net";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import type { Workspace } from "./workspace";

const LETTER: Record<GitMark, string> = { modified: "M", untracked: "U", added: "A", deleted: "D" };
const ST = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
} as const;

async function fetchJson<T>(url: string, fallback: T): Promise<T> {
  const res = await http(url);
  return res.ok ? ((await res.json()) as T) : fallback;
}

/** The directories of `shown` read so far: a folder's children are fetched when it opens. */
const [dirs, setDirs] = createStore<Record<string, TreeEntry[]>>({});
const asked = new Set<string>();
let shown = "";
function read(project: string, dir: string): void {
  if (!project) return;
  if (project !== shown) {
    shown = project;
    asked.clear();
    setDirs(reconcile({}));
  }
  if (asked.has(dir)) return;
  asked.add(dir);
  const p = encodeURIComponent(project);
  void fetchJson<TreeEntry[]>(`/api/tree?p=${p}&dir=${encodeURIComponent(dir)}`, []).then((rows) => {
    if (project === shown) setDirs(dir, rows);
  });
}

/** The dot files a project shares (they are its own), shown with the rest. */
const SHARED = new Set([".github", ".gitignore", ".gitattributes", ".editorconfig", ".tmrw", ".claude"]);
/** The personal and hidden files (.bashrc, .env, .zshrc…): out of sight until asked, unless changed. */
const [showHidden, setShowHidden] = createSignal(false);
const hidden = (e: TreeEntry) => e.name.startsWith(".") && !SHARED.has(e.name) && !e.git;

const parentOf = (path: string) => (path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "");

/** Moves `from` into the folder `to` (empty: the root), then reads again the two folders it changed. */
async function moveInto(project: string, from: string, to: string): Promise<void> {
  if (parentOf(from) === to || to === from || to.startsWith(`${from}/`)) return;
  const res = await http("/api/move", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ p: project, from, to }),
  });
  if (!res.ok) return toast(await res.text());
  for (const dir of [parentOf(from), to]) {
    asked.delete(dir);
    read(project, dir);
  }
  toast(t("code.moved", { path: (await res.json()) as string }));
}

/** Dragging a tree line drops it into a folder line, or into the folder of a file line. */
const DRAG = "application/x-tmrw-path";
const dragOf = (path: string) => ({
  draggable: true,
  onDragStart: (ev: DragEvent) => ev.dataTransfer?.setData(DRAG, path),
});
const dropOn = (project: () => string, dir: string) => ({
  onDragOver: (ev: DragEvent) => {
    if (ev.dataTransfer?.types.includes(DRAG)) {
      ev.preventDefault();
      ev.stopPropagation();
      (ev.currentTarget as HTMLElement).classList.add("drop");
    }
  },
  onDragLeave: (ev: DragEvent) => (ev.currentTarget as HTMLElement).classList.remove("drop"),
  onDrop: (ev: DragEvent) => {
    (ev.currentTarget as HTMLElement).classList.remove("drop");
    const from = ev.dataTransfer?.getData(DRAG);
    if (!from) return;
    ev.preventDefault();
    ev.stopPropagation();
    void moveInto(project(), from, dir);
  },
});

/** The session that modifies this file in its worktree, once its folder has been read. */
export const sessionOf = (path: string): string | null =>
  dirs[path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : ""]?.find((e) => e.path === path)
    ?.session ?? null;

/** The actions of a tree entry (ADR 0024): open or fold first, then the path, then the agent working on it. */
const actionsOf = defineActions("file", (e: TreeEntry, ws: Workspace): Act[] => {
  const out: Act[] = [
    e.dir
      ? { id: "toggle", label: t("code.a.toggle"), run: () => ws.toggleDir(e.path), keys: "Enter" }
      : { id: "open", label: t("code.a.open"), run: () => ws.openFile(e.path), keys: "Enter" },
    {
      id: "copy",
      label: t("code.a.copy"),
      run: () => void navigator.clipboard?.writeText(e.path).then(() => toast(t("session.insp.copied"))),
    },
  ];
  const session = e.session;
  if (session)
    out.push({
      id: "session",
      label: t("code.a.session"),
      run: () => ws.show({ kind: "session", id: `s:${session}`, session }),
    });
  return out;
});

/** The actions on several picked files: open them all, copy their paths. */
const groupActsOf = defineActions("files", (paths: string[], ws: Workspace): Act[] => {
  const n = paths.length;
  return [
    {
      id: "open",
      label: `${t("code.a.open")} (${n})`,
      run: () => {
        for (const path of paths) ws.openFile(path);
      },
    },
    {
      id: "copy",
      label: `${t("code.a.copy")} (${n})`,
      run: () =>
        void navigator.clipboard?.writeText(paths.join("\n")).then(() => toast(t("session.insp.copied"))),
    },
  ];
});

type Menu = ReturnType<typeof useActionMenu<TreeEntry>>;

function Nodes(props: {
  project: string;
  dir: string;
  depth: number;
  ws: Workspace;
  menu: Menu;
  picked: () => ReadonlySet<string>;
}) {
  createEffect(() => read(props.project, props.dir));
  return (
    <For each={(dirs[props.dir] ?? []).filter((e) => showHidden() || !hidden(e))}>
      {(e) => {
        const pad = () => ({ "padding-left": `${6 + props.depth * 12}px` });
        const letter = () => (e.git ? LETTER[e.git] : "");
        const open = () => e.dir && props.ws.openDirs().has(e.path);
        const agent = () => state.sessions.find((s) => s.id === e.session);
        return (
          <>
            <Show
              when={e.dir}
              fallback={
                <div
                  class={`tn ${letter()} ${props.ws.activePath() === e.path ? "on" : ""}`}
                  classList={{ picked: props.picked().has(e.path) }}
                  data-path={e.path}
                  style={pad()}
                  title={agent() ? `${agent()?.title}` : e.path}
                  onClick={() => props.ws.openFile(e.path)}
                  {...props.menu.on(e)}
                  {...dragOf(e.path)}
                  {...dropOn(() => props.project, parentOf(e.path))}
                >
                  <span />
                  <Icon name="file" class="fi" />
                  <span class="nm">{e.name}</span>
                  {e.session ? (
                    <span class="ag" />
                  ) : (
                    letter() && <span class={`gs ${letter()}`}>{letter()}</span>
                  )}
                </div>
              }
            >
              <div
                class={`tn dir ${open() ? "open" : ""} ${letter()}`}
                style={pad()}
                onClick={() => props.ws.toggleDir(e.path)}
                {...props.menu.on(e)}
                {...dragOf(e.path)}
                {...dropOn(() => props.project, e.path)}
              >
                <Icon name="right" class="car" />
                <Icon name="folder" class="fi" />
                <span class="nm">{e.name}</span>
                {letter() && <span class={`gs ${letter()}`}>{letter()}</span>}
              </div>
            </Show>
            <Show when={open()}>
              <Nodes
                project={props.project}
                dir={e.path}
                depth={props.depth + 1}
                ws={props.ws}
                menu={props.menu}
                picked={props.picked}
              />
            </Show>
          </>
        );
      }}
    </For>
  );
}

export function Files(props: { project: string; ws: Workspace }) {
  const menu = useActionMenu<TreeEntry>((e) => actionsOf(e, props.ws));
  /** Ctrl or Cmd + click picks a file, Shift + click the run of visible files from the last picked; Escape lets go. */
  const [picked, setPicked] = createSignal<ReadonlySet<string>>(new Set());
  let anchor: string | null = null;
  let root!: HTMLDivElement;
  const onPickClick = (e: MouseEvent) => {
    if (!(e.ctrlKey || e.metaKey || e.shiftKey)) return;
    const el = (e.target as Element).closest<HTMLElement>(".tn[data-path]");
    const path = el?.dataset.path;
    if (!path) return;
    e.preventDefault();
    e.stopPropagation();
    const next = new Set(picked());
    const rows = [...root.querySelectorAll<HTMLElement>(".tn[data-path]")].map((r) => r.dataset.path ?? "");
    const from = anchor ? rows.indexOf(anchor) : -1;
    const at = rows.indexOf(path);
    if (e.shiftKey && from >= 0)
      for (const p of rows.slice(Math.min(from, at), Math.max(from, at) + 1)) next.add(p);
    else if (!next.delete(path)) next.add(path);
    anchor = path;
    setPicked(next);
  };
  const onPickKey = (e: KeyboardEvent) => {
    if (e.key === "Escape" && picked().size > 0) setPicked(new Set<string>());
  };
  /** The menu of a picked file acts on the whole selection. */
  const menuActs = (e: TreeEntry) =>
    !e.dir && picked().has(e.path) && picked().size > 1
      ? groupActsOf([...picked()], props.ws)
      : actionsOf(e, props.ws);
  return (
    <div
      class="tree"
      ref={(el) => {
        root = el;
        el.addEventListener("click", onPickClick, true);
      }}
      onKeyDown={onPickKey}
    >
      <Nodes project={props.project} dir="" depth={0} ws={props.ws} menu={menu} picked={picked} />
      <Show when={(dirs[""] ?? []).some(hidden)}>
        <button class="linkish tree-hidden" type="button" onClick={() => setShowHidden(!showHidden())}>
          {t(showHidden() ? "code.hide_hidden" : "code.show_hidden")}
        </button>
      </Show>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={menuActs(m().of)} close={menu.close} />}
      </Show>
    </div>
  );
}

function Mark(props: { text: string; q: string }) {
  const i = () => props.text.toLowerCase().indexOf(props.q.toLowerCase());
  return (
    <Show when={props.q && i() >= 0} fallback={props.text}>
      {props.text.slice(0, i())}
      <mark>{props.text.slice(i(), i() + props.q.length)}</mark>
      {props.text.slice(i() + props.q.length)}
    </Show>
  );
}

export function SearchPane(props: { project: string; ws: Workspace; onOpen: () => void }) {
  const [q, setQ] = createSignal("");
  const [hits, setHits] = createSignal<FileHits[]>([]);
  let timer = 0;
  let seq = 0;
  const run = (value: string) => {
    setQ(value);
    clearTimeout(timer);
    if (value.trim().length < 2) return setHits([]);
    timer = window.setTimeout(async () => {
      const mine = ++seq;
      const p = encodeURIComponent(props.project);
      const rows = await fetchJson<FileHits[]>(`/api/search?p=${p}&q=${encodeURIComponent(value)}`, []);
      if (mine === seq) setHits(rows);
    }, 200);
  };
  onCleanup(() => clearTimeout(timer));
  return (
    <>
      <input
        name="search"
        class="sr-in"
        placeholder={t("code.search_ph")}
        spellcheck={false}
        value={q()}
        ref={(el) => queueMicrotask(() => el.focus())}
        onInput={(e) => run(e.currentTarget.value)}
      />
      <Show when={q().trim().length >= 2 && !hits().length}>
        <div class="sr-f">{t("code.no_hit")}</div>
      </Show>
      <For each={hits()}>
        {(f) => (
          <>
            <div class="sr-f">
              <Icon name="file" />
              <b>{f.path}</b>
              <span>{f.hits.length}</span>
            </div>
            <Index each={f.hits.slice(0, 8)}>
              {(h) => (
                <span
                  class="sr-h"
                  onClick={() => {
                    props.ws.openFile(f.path, h().line);
                    props.onOpen();
                  }}
                >
                  <Mark text={h().text.trim()} q={q()} />
                </span>
              )}
            </Index>
          </>
        )}
      </For>
    </>
  );
}

export function GitPane(props: {
  ws: Workspace;
  project: string;
  git: GitState | null | undefined;
  refetch: () => void;
  onOpen: () => void;
}) {
  const git = () => props.git;
  const [msg, setMsg] = createSignal("");
  const [committing, commit] = inFlight(async () => {
    const branch = git()?.branch ?? "";
    if (!msg().trim() || !(await send({ cmd: "commit", project: props.project, message: msg().trim() })))
      return;
    toast(t("code.committed", { branch }));
    setMsg("");
    props.refetch();
  });

  return (
    <Show when={git()}>
      {(g) => (
        <>
          <div class="commit">
            <textarea
              name="commit-message"
              placeholder={t("code.commit_ph")}
              value={msg()}
              onInput={(e) => setMsg(e.currentTarget.value)}
            />
            <div class="row">
              <button
                class="btn primary sm"
                type="button"
                disabled={!msg().trim() || committing()}
                aria-busy={committing()}
                onClick={() => void commit()}
              >
                {t("code.commit")}
              </button>
            </div>
          </div>
          <div class="label" style={{ margin: "0 2px 4px" }}>
            {t("code.changes", { branch: g().branch })}
          </div>
          <div class="git-l">
            <Show when={!g().changes.length}>
              <div class="muted" style={{ padding: "4px 6px" }}>
                {t("code.clean")}
              </div>
            </Show>
            <For each={g().changes}>
              {(c) => (
                <div
                  class={`tn ${LETTER[c.mark]}`}
                  onClick={() => {
                    if (!c.path.endsWith("/")) {
                      props.ws.openFile(c.path);
                      props.onOpen();
                    }
                  }}
                >
                  <span class={`gs ${LETTER[c.mark]}`}>{LETTER[c.mark]}</span>
                  <span class="nm">
                    {c.path}
                    {c.note && <small>{c.note}</small>}
                  </span>
                  <span />
                </div>
              )}
            </For>
          </div>
          <Show when={g().worktrees.length}>
            <div class="label" style={{ margin: "14px 2px 4px" }}>
              {t("code.worktrees")}
            </div>
            <div class="git-l">
              <For each={g().worktrees}>
                {(w) => (
                  <div
                    class="tn"
                    onClick={() =>
                      props.ws.show({ kind: "session", id: `s:${w.session}`, session: w.session })
                    }
                  >
                    <span class={`st ${ST[w.state]}`} />
                    <span class="nm">
                      {w.branch}
                      <small>{w.title}</small>
                    </span>
                    <span />
                  </div>
                )}
              </For>
            </div>
          </Show>
        </>
      )}
    </Show>
  );
}

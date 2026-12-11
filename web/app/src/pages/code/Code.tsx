import { createSignal, For, lazy, onCleanup, onMount, Show } from "solid-js";
import { send, state } from "../../data";
import { homePath, projectName } from "../../format";
import type { Extensions } from "../../gen/Extensions";
import type { GitState } from "../../gen/GitState";
import { t } from "../../i18n";
import { createResource } from "../../resource";
import { href, navigate, param, project } from "../../router";
import { Icon, Logo } from "../../shell/Icon";
import { toast } from "../../ui";
import { LEVELS, levelOf, setLevel } from "../../ui/Autonomy";
import { Center, ProgramIcon, titleOf } from "./Center";
import { Files, GitPane, SearchPane } from "./Tree";
import { createWorkspace, type Program } from "./workspace";
import "./code.css";
import { http } from "../../net";

const QuickOpen = lazy(() => import("./QuickOpen"));

const ST = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
} as const;
const HEALTH = { on_track: "", at_risk: "risk", blocked: "blocked" } as const;
const PROGRAMS: Program[] = ["claude", "codex", "tmrw", "shell"];
const LANGUAGE: Record<string, string> = {
  rust: "Rust",
  typescript: "TypeScript",
  markdown: "Markdown",
  json: "JSON",
  toml: "TOML",
  shell: "Shell",
  text: "Texte",
};

async function fetchJson<T>(url: string): Promise<T | null> {
  const res = await http(url);
  return res.ok ? ((await res.json()) as T) : null;
}

export default function Code() {
  const pid = () => project() || state.projects[0]?.id || "";
  const ws = createWorkspace(pid);
  const proj = () => state.projects.find((p) => p.id === pid());
  const host = () => state.hosts.find((h) => h.id === proj()?.host)?.name ?? state.hosts[0]?.name ?? "";
  const [git, { refetch }] = createResource(pid, (p) =>
    p ? fetchJson<GitState>(`/api/git?p=${encodeURIComponent(p)}`) : null,
  );
  const [extensions] = createResource(pid, (p) =>
    fetchJson<Extensions>(`/api/extensions?p=${encodeURIComponent(p)}`),
  );

  const [pane, setPane] = createSignal<"files" | "search" | "git">("files");
  const [showTree, setShowTree] = createSignal(false);
  const [panel, setPanel] = createSignal(innerWidth > 1280);
  const [quick, setQuick] = createSignal(false);
  const [menu, setMenu] = createSignal<"term" | "level" | null>(null);
  let counter = 0;

  const openTerminal = (program: Program, session: string | null = null) => {
    const id = session ? `t:${program}:${session}` : `t:${program}:${++counter}`;
    ws.show({ kind: "term", id, program, title: program, session });
    setMenu(null);
  };
  const save = async (path: string) => {
    const b = ws.buffers[path];
    if (!b || b === "missing") return;
    if (await send({ cmd: "save_file", project: pid(), path, text: b.text })) {
      ws.markSaved(path);
      toast(t("code.saved", { path }), { ms: 1800 });
    }
  };

  const working = () => state.sessions.filter((s) => s.project === pid() && s.state === "working");
  const terminals = () => Object.values(ws.tabs).filter((x) => x.kind === "term").length;

  onMount(() => {
    document.body.classList.add("compact-rail");
    const file = param("file");
    if (file) ws.openFile(file);
    const close = (e: MouseEvent) => {
      if (!(e.target as Element).closest(".menu-w")) setMenu(null);
    };
    const keys = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;
      const k = e.key.toLowerCase();
      if (k === "p" && !e.shiftKey) {
        e.preventDefault();
        setQuick(true);
      } else if (e.key === "`") {
        e.preventDefault();
        openTerminal("shell");
      } else if (e.key === "\\") {
        e.preventDefault();
        ws.split();
      } else if (e.shiftKey && k === "f") {
        e.preventDefault();
        setPane("search");
      }
    };
    document.addEventListener("click", close);
    document.addEventListener("keydown", keys);
    onCleanup(() => {
      document.body.classList.remove("compact-rail");
      document.removeEventListener("click", close);
      document.removeEventListener("keydown", keys);
    });
  });

  const skills = () => (extensions()?.items ?? []).filter((x) => x.kind === "skill" && x.scope === pid());
  const agents = () => (extensions()?.items ?? []).filter((x) => x.kind === "agent" && x.scope === pid());
  const goals = () =>
    state.objectives.filter(
      (o) => o.project === pid() && o.done < o.total && (o.autopilot !== "manual" || o.health !== "on_track"),
    );
  const newWith = (text: string) => `/new?q=${encodeURIComponent(text)}`;
  const buffer = () => {
    const p = ws.activePath();
    const b = p ? ws.buffers[p] : undefined;
    return b && b !== "missing" ? b : null;
  };

  return (
    <div class="pg-code" style="display:contents">
      <div
        class={`ide ${panel() ? "" : "no-panel"} ${showTree() ? "show-tree" : ""} ${panel() && innerWidth <= 1280 ? "show-panel" : ""}`}
      >
        <header class="itop">
          <button
            class="ib hide-desk"
            type="button"
            title={t("code.tree")}
            onClick={() => setShowTree(!showTree())}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M3 6h18M3 12h18M3 18h18" />
            </svg>
          </button>
          <span class="pn" title={proj()?.path}>
            <span class={`pdot p${proj()?.color ?? 0}`} />
            <span class="nm">{projectName(pid())}</span>
            <small>{homePath(proj()?.path ?? "")}</small>
          </span>
          <span class="pill-b" title={t("code.branch")}>
            <Icon name="branch" />
            <span class="lbl">{proj()?.branch}</span>
            <Show when={(proj()?.ahead ?? 0) > 0}>
              <span class="ahead">↑{proj()?.ahead}</span>
            </Show>
          </span>
          <span class="sp" />
          <span class="menu-w">
            <button
              class="pill-b"
              type="button"
              aria-haspopup="menu"
              title={t("lvl.title")}
              onClick={(e) => {
                e.stopPropagation();
                setMenu(menu() === "level" ? null : "level");
              }}
            >
              <span class="lbl">{t(`lvl.${levelOf(pid())}` as const)}</span>
              <Icon name="down" />
            </button>
            <div class="dd" role="menu" hidden={menu() !== "level"}>
              <For each={LEVELS}>
                {(l) => (
                  <button
                    type="button"
                    role="menuitemradio"
                    aria-checked={levelOf(pid()) === l}
                    onClick={() => {
                      setLevel(pid(), l);
                      setMenu(null);
                    }}
                  >
                    <Show when={levelOf(pid()) === l} fallback={<span />}>
                      <Icon name="check" />
                    </Show>
                    <b>{t(`lvl.${l}` as const)}</b>
                    <small>{t(`lvl.${l}_note` as const)}</small>
                  </button>
                )}
              </For>
              <div class="sep" />
              <button
                type="button"
                title={t("view.next_title")}
                onClick={() => {
                  void send({ cmd: "pilot_next", project: pid() });
                  toast(t("view.next_sent"));
                  setMenu(null);
                }}
              >
                <Icon name="play" />
                <b>{t("view.next")}</b>
                <small>{t("view.next_title")}</small>
              </button>
            </div>
          </span>
          <button class="qo" type="button" onClick={() => setQuick(true)}>
            <Icon name="search" />
            <span>{t("code.open_file")}</span>
            <kbd>⌃P</kbd>
          </button>
          <span class="menu-w">
            <button
              class="pill-b"
              type="button"
              aria-haspopup="menu"
              onClick={(e) => {
                e.stopPropagation();
                setMenu(menu() === "term" ? null : "term");
              }}
            >
              <Icon name="terminal" />
              <span class="lbl">{t("code.terminal")}</span>
            </button>
            <div class="dd" role="menu" hidden={menu() !== "term"}>
              <For each={PROGRAMS}>
                {(p) => (
                  <button type="button" onClick={() => openTerminal(p)}>
                    <ProgramIcon program={p} />
                    <b>{t(`code.t.${p}` as const)}</b>
                    <small>{t(`code.t.${p}_d` as const, { path: homePath(proj()?.path ?? "") })}</small>
                  </button>
                )}
              </For>
              <Show when={working().length || ws.hiddenTerminals().length}>
                <div class="sep" />
              </Show>
              <For each={working().slice(0, 3)}>
                {(s) => (
                  <button type="button" onClick={() => openTerminal("claude", s.id)}>
                    <Icon name="bot" />
                    <b>{t("code.attach", { title: titleOf(s.id) })}</b>
                    <small>{t("code.attach_d")}</small>
                  </button>
                )}
              </For>
              <For each={ws.hiddenTerminals()}>
                {(tab) => (
                  <button
                    type="button"
                    onClick={() => {
                      ws.show(tab);
                      setMenu(null);
                    }}
                  >
                    <Icon name="terminal" />
                    <b>{tab.kind === "term" ? tab.title : ""}</b>
                    <small>{t("code.hidden")}</small>
                  </button>
                )}
              </For>
            </div>
          </span>
          <a class="btn primary sm" href={href("/new", pid())}>
            {t("code.session_btn")}
          </a>
          <button
            class="ib"
            type="button"
            title={t("code.panel")}
            aria-pressed={panel()}
            onClick={() => setPanel(!panel())}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <rect x="3" y="4" width="18" height="16" rx="2" />
              <path d="M15 4v16" />
            </svg>
          </button>
        </header>

        <aside class="tree-pane" aria-label={t("code.tree")}>
          <div class="tp-tabs" role="tablist">
            <button type="button" aria-pressed={pane() === "files"} onClick={() => setPane("files")}>
              {t("code.files")}
            </button>
            <button type="button" aria-pressed={pane() === "search"} onClick={() => setPane("search")}>
              {t("code.search")}
            </button>
            <button type="button" aria-pressed={pane() === "git"} onClick={() => setPane("git")}>
              {t("code.git")}
              <Show when={git()?.changes.length}>
                <span class="n">{git()?.changes.length}</span>
              </Show>
            </button>
          </div>
          <div class="tp-body">
            <Show when={pane() === "files"}>
              <Files project={pid()} ws={ws} />
            </Show>
            <Show when={pane() === "search"}>
              <SearchPane project={pid()} ws={ws} onOpen={() => setShowTree(false)} />
            </Show>
            <Show when={pane() === "git"}>
              <GitPane
                ws={ws}
                project={pid()}
                git={git()}
                refetch={() => void refetch()}
                onOpen={() => setShowTree(false)}
              />
            </Show>
          </div>
        </aside>

        <Center ws={ws} project={pid()} host={host()} onSave={save} openTerminal={openTerminal} />

        <aside class="pp" aria-label={t("code.panel")}>
          <h4>
            {t("code.p.sessions")} <a href={href("/", pid())}>{t("code.p.today")}</a>
          </h4>
          <For
            each={state.sessions.filter(
              (s) => s.project === pid() && s.state !== "queued" && s.state !== "waiting",
            )}
          >
            {(s) => (
              <div class="it" onClick={() => ws.show({ kind: "session", id: `s:${s.id}`, session: s.id })}>
                <span class={`st ${ST[s.state]}`} />
                <span class="tx">{titleOf(s.id)}</span>
              </div>
            )}
          </For>
          <Show when={goals().length > 0}>
            <h4>
              {t("code.p.goals")} <a href={href("/autonomy", pid())}>{t("code.p.all")}</a>
            </h4>
            <For each={goals()}>
              {(o) => (
                <a
                  class="ob"
                  href={href(`/autonomy?o=${encodeURIComponent(o.id)}`, pid())}
                  style={{ color: "inherit", "text-decoration": "none" }}
                >
                  <span class="row">
                    <span>{(o.name.split(" :")[0] ?? o.name).split(" (")[0]}</span>
                    <span class="num muted">
                      {o.done}/{o.total}
                    </span>
                  </span>
                  <span class={`pb ${HEALTH[o.health]}`}>
                    <i style={{ width: `${(o.done / o.total) * 100}%` }} />
                  </span>
                </a>
              )}
            </For>
          </Show>
          <h4>{t("code.p.skills")}</h4>
          <div class="chips">
            <For
              each={skills()}
              fallback={
                <span class="muted" style={{ "font-size": "var(--fs-xs)" }}>
                  {t("code.p.none")}
                </span>
              }
            >
              {(x) => (
                <button
                  type="button"
                  title={x.description}
                  onClick={() => navigate(newWith(`/${x.name} `), { project: pid() })}
                >
                  /{x.name}
                </button>
              )}
            </For>
          </div>
          <h4>{t("code.p.agents")}</h4>
          <div class="chips">
            <For
              each={agents()}
              fallback={
                <span class="muted" style={{ "font-size": "var(--fs-xs)" }}>
                  {t("code.p.none")}
                </span>
              }
            >
              {(x) => (
                <button
                  type="button"
                  title={`${x.description} · ${x.model ?? ""}`}
                  onClick={() => navigate(newWith(`@${x.name} `), { project: pid() })}
                >
                  @{x.name}
                </button>
              )}
            </For>
          </div>
          <h4>{t("code.p.repo")}</h4>
          <div class="repo">
            <Show
              when={proj()?.github}
              fallback={
                <div class="muted">
                  <Icon name="folder" />
                  {t("code.p.local")}
                </div>
              }
            >
              <div>
                <Logo name="github" />
                <span class="mono">{proj()?.repo}</span>
              </div>
            </Show>
            <div>
              <Icon name="branch" />
              <span class="mono">{proj()?.branch}</span>
              <Show when={(proj()?.ahead ?? 0) > 0}>
                <span class="muted">↑{proj()?.ahead}</span>
              </Show>
            </div>
          </div>
          <h4>
            {t("code.p.settings")} <a href={href("/settings", pid())}>{t("code.p.open")}</a>
          </h4>
          <div class="repo">
            <div class="muted">
              {t((proj()?.slots ?? 0) > 1 ? "code.p.rules_other" : "code.p.rules_one", {
                autonomy: t(`lvl.${levelOf(pid())}` as const),
                slots: proj()?.slots ?? 0,
              })}
            </div>
          </div>
        </aside>

        <footer class="sbar">
          <span>
            <Icon name="branch" /> {proj()?.branch}
            <Show when={(proj()?.ahead ?? 0) > 0}> ↑{proj()?.ahead}</Show>
          </span>
          <span>{host()}</span>
          <span class="run">
            ● {t(working().length > 1 ? "code.s.agents_other" : "code.s.agents_one", { n: working().length })}
          </span>
          <span>{t(terminals() > 1 ? "code.s.terms_other" : "code.s.terms_one", { n: terminals() })}</span>
          <span class="sp" />
          <Show when={buffer()}>
            {(b) => (
              <>
                <span>{t("code.s.pos", { line: ws.cursor()[0], col: ws.cursor()[1] })}</span>
                <span>{LANGUAGE[b().language] ?? b().language}</span>
                <span>UTF-8 · LF</span>
              </>
            )}
          </Show>
        </footer>
      </div>
      <Show when={quick()}>
        <QuickOpen project={pid()} onPick={(p) => ws.openFile(p)} onClose={() => setQuick(false)} />
      </Show>
    </div>
  );
}

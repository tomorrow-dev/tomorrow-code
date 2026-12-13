import { createEffect, createSignal, For, lazy, on, onCleanup, onMount, Show, Suspense } from "solid-js";
import { online, send, state } from "../../data";
import { Starting } from "../../doing/Agent";
import { useItems } from "../../doing/items";
import { sessionTitle } from "../../doing/rules";
import { plainDate, plainTitle } from "../../format";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SessionState } from "../../gen/SessionState";
import { t } from "../../i18n";
import { Lazy } from "../../lazy";
import { NEW_SESSION } from "../../nav";
import { href, navigate, param } from "../../router";
import { Icon } from "../../shell/Icon";
import { ask, dismissable, setSessionCommands, toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { ErrorCard } from "../../ui/ErrorCard";
import { Resume } from "../shared/Resume";
import { AskForm, AskLine } from "./AskForm";
import { archiveSession, branchSession, duplicateSession } from "./branch";
import { Queued, SessionComposer, Todos } from "./Dock";
import { exitSession } from "./exit";
import { exportSession } from "./exportText";
import { ExitCard, TurnView } from "./Feed";
import { CostLine, subscribed } from "./Foot";
import { type Overlay, Overlays } from "./Inspect";
import { plainText } from "./md";
import { Panel } from "./Panel";
import { PermissionCard } from "./PermissionCard";
import {
  diffOpen,
  panelAsk,
  previewPath,
  setDiffOpen,
  setPreviewPath,
  setSheet,
  sheet,
  shellRuns,
} from "./previewState";
import { askRename } from "./rename";
import { ShowMe } from "./ShowMe";
import { createSessionDetail, setRoots, setTitles } from "./store";
import { TicketQuestions } from "./TicketQuestions";
import { undoAll } from "./undoAll";
import "./session.css";

const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};
const PANEL_KEY = "tmrw-panel";
/** The key that opens the narrative, as `onKey` reads it. */
const INSPECT_KEY = "o";
const DiffPanel = lazy(() => import("./DiffSheet").then((m) => ({ default: m.DiffPanel })));
const Preview = lazy(() => import("./Preview"));
const ModelSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.ModelSheet })));
const SkillsSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.SkillsSheet })));
const McpSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.McpSheet })));
const AccountsSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.AccountsSheet })));
const SandboxSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.SandboxSheet })));
const HooksSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.HooksSheet })));
const MemorySheet = lazy(() => import("./Sheets").then((m) => ({ default: m.MemorySheet })));
const ContextSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.ContextSheet })));
const PermissionsSheet = lazy(() => import("./Sheets").then((m) => ({ default: m.PermissionsSheet })));

/** « 3 fichiers +42 −12 » of the header: what the session changed, absent while it changed nothing. */
const changes = (d: SessionDetail) =>
  d.files.length > 0
    ? {
        files: d.files.length,
        added: d.files.reduce((n, f) => n + f.added, 0),
        removed: d.files.reduce((n, f) => n + f.removed, 0),
      }
    : null;

/** The share of the budget spent, in the header once it changes a decision: from 80 %; the panel always has it. */
const budgetAlert = (pct: number | null) => (pct !== null && pct >= 80 ? pct : null);
/** Amber from 85 %, red from 100 %, as the footer of the TUI. */
const budgetClass = (pct: number) => (pct >= 100 ? "bad" : pct >= 85 ? "warn" : "");

export default function SessionPage() {
  // A short id (`2a1ef0d8`, as the terminal and the notifications say it) opens the session it starts.
  const session = createSessionDetail(() => {
    const asked = param("s") ?? "";
    if (!asked || state.sessions.some((x) => x.id === asked)) return asked;
    return state.sessions.find((x) => x.id.startsWith(asked))?.id ?? asked;
  });
  const items = useItems();
  const [heldDismissed, setHeldDismissed] = createSignal(false);
  /** The answers come whole from now on (Settings > Advanced): the stream no longer shows them in pieces. */
  const completeAnswers = () => {
    void send({ cmd: "set_setting", scope: "global", key: "completeAnswers", value: { t: "bool", v: true } });
    setHeldDismissed(true);
    toast(t("session.stream_complete_on"));
  };
  onCleanup(() => {
    session.dispose();
    setDiffOpen(null);
  });
  // The stream of a loaded session that stays cut for a moment: said on the page, with a way to take it up again.
  const [cut, setCut] = createSignal(false);
  createEffect(() => {
    // Offline, the banner of the app says it already.
    if (session.connected() || !online() || session.load() === "loading" || session.load() === "missing")
      return setCut(false);
    // Past the browser's own retry (3 s) and the page's ({REVIVE_MS} in the store): a reconnection on its way says nothing.
    const timer = setTimeout(() => setCut(true), 9000);
    onCleanup(() => clearTimeout(timer));
  });
  // Back online, a session that could not be read is read again.
  createEffect(on(online, (on) => on && session.load() === "error" && session.retry(), { defer: true }));
  const d = () => session.detail();
  createEffect(() => {
    const head = d()?.head;
    setRoots(head ? [head.worktree, head.project].filter(Boolean) : []);
  });
  createEffect(() => {
    const project = d()?.head.project;
    setTitles(
      new Map(
        items()
          .filter((i) => i.project === project)
          .map((i) => [i.id, plainText(i.title)]),
      ),
    );
  });
  /** The line of the session in the list: its ticket and when it started. */
  const row = () => state.sessions.find((x) => x.id === d()?.head.id);
  createEffect(() =>
    setSessionCommands(d()?.commands.map((c) => ({ name: c.name, summary: c.summary })) ?? []),
  );
  onCleanup(() => setSessionCommands([]));

  const [panelOpen, setPanelOpen] = createSignal(
    (() => {
      try {
        return innerWidth > 1280 && localStorage.getItem(PANEL_KEY) === "1";
      } catch {
        return false;
      }
    })(),
  );
  const setPanel = (open: boolean) => {
    setPanelOpen(open);
    try {
      localStorage.setItem(PANEL_KEY, open ? "1" : "0");
    } catch {}
  };

  createEffect(on(panelAsk, (n) => n > 0 && setPanel(true), { defer: true }));

  // The tab bar gives way to the input on this page (mockup rule on `body[data-page="session"]`).
  onMount(() => {
    document.body.dataset.page = "session";
    onCleanup(() => delete document.body.dataset.page);
  });

  // The page scrolls, not the feed: it opens on the last turn and follows the stream while the reader is at the
  // bottom; it leaves the scroll alone otherwise.
  let feed: HTMLDivElement | undefined;
  let stick = true;
  const page = () => document.scrollingElement ?? document.documentElement;
  const onScroll = () => {
    const s = page();
    stick = s.scrollHeight - s.scrollTop - s.clientHeight < 120;
  };
  const follow = () => {
    if (stick) page().scrollTop = page().scrollHeight;
  };
  createEffect(
    on(
      () => param("s"),
      () => (stick = true),
    ),
  );
  onMount(() => addEventListener("scroll", onScroll, { passive: true }));
  onCleanup(() => removeEventListener("scroll", onScroll));

  const [overlay, setOverlay] = createSignal<Overlay | null>(null);
  const [todosOpen, setTodosOpen] = createSignal(false);
  let lastEsc = 0;
  /** A menu, list or sheet open on the page, which Escape closes before anything else. */
  const openLayer = () =>
    document.querySelector('[role="menu"]:not([hidden]), [role="listbox"]:not([hidden]), dialog[open]') !==
    null;
  const onKey = (e: KeyboardEvent) => {
    if (overlay()) return;
    // Ctrl+T as in Claude Code, where the browser lets it through (an installed app); Alt+T everywhere.
    const tasks =
      (e.ctrlKey && !e.altKey && e.key === "t") ||
      (e.altKey && !e.ctrlKey && !e.metaKey && e.code === "KeyT");
    if (tasks) {
      e.preventDefault();
      return setTodosOpen(!todosOpen());
    }
    if (e.ctrlKey && e.key === "o") {
      e.preventDefault();
      const steps = [...(feed?.querySelectorAll<HTMLDetailsElement>("details.z, details.zg") ?? [])];
      const open = steps.some((x) => !x.open);
      for (const x of steps) x.open = open;
      return;
    }
    const el = e.target as HTMLElement;
    if (
      ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) ||
      el.isContentEditable ||
      e.ctrlKey ||
      e.metaKey
    )
      return;
    // Escape first closes what is open (a menu, a list, a sheet): it never interrupts the turn behind it.
    if (e.key === "Escape" && (e.defaultPrevented || menu() || openLayer())) {
      setMenu(false);
      return;
    }
    if (e.key === "p") setPanel(!panelOpen());
    else if (e.key === INSPECT_KEY) setOverlay("inspect");
    else if (e.key === "t") setOverlay("plan");
    else if (e.key === "Escape" && d()?.head.state === "working") interrupt();
    else if (e.key === "Escape") {
      if (e.timeStamp - lastEsc < 600) setOverlay("rewind");
      lastEsc = e.timeStamp;
    }
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const [picked, setPicked] = createSignal("");
  const grabSelection = () => setPicked(window.getSelection()?.toString().trim() ?? "");
  const pin = () => {
    const id = d()?.head.id;
    if (!id || !picked()) return;
    void send({ cmd: "session", session: id, command: { type: "pin", text: picked() } });
    toast(t("session.pinned"));
    window.getSelection()?.removeAllRanges();
    setPicked("");
  };
  const interrupt = () => {
    const id = d()?.head.id;
    if (!id) return;
    void send({ cmd: "session", session: id, command: { type: "interrupt" } });
    toast(t("session.t.interrupted"));
  };
  const openDiff = () => {
    const id = d()?.head.id;
    if (!id) return;
    void send({ cmd: "session", session: id, command: { type: "diff", scope: "session" } });
    setDiffOpen({ from: "git", scope: "session" });
  };
  /** A link with `diff=1` (« Voir le diff » of a merge request) opens the diff once the session is read. */
  createEffect(
    on(
      () => param("diff") === "1" && d()?.head.id,
      (ready) => {
        if (ready) openDiff();
      },
    ),
  );
  const undoTurn = () => {
    const id = d()?.head.id;
    if (!id) return;
    void send({ cmd: "session", session: id, command: { type: "undo" } });
    toast(t("session.t.undone"));
  };

  const [menu, setMenu] = createSignal(false);
  let more: HTMLSpanElement | undefined;
  // Escape and a press outside close the menu and stop there: the turn behind it goes on.
  dismissable(
    () => more,
    menu,
    () => setMenu(false),
  );
  const endSession = async (detail: SessionDetail) => {
    const sure = await ask(t("session.exit_confirm"), { choices: [t("session.exit_do")] });
    if (sure) exitSession(detail);
  };
  /** The actions of the open session (ADR 0024): its ⋯ and the right click on its header draw from them. */
  const headActs = defineActions("session_page", (detail: SessionDetail): Act[] => [
    { id: "new", label: t("session.new"), icon: "plus", run: () => navigate(NEW_SESSION.path) },
    {
      id: "rename",
      label: t("session.rename"),
      icon: "pencil",
      run: () => void askRename(detail.head.id, detail.head.title),
    },
    {
      id: "fork",
      label: t("session.branch"),
      icon: "gitfork",
      run: () => void branchSession(detail.head.id),
    },
    {
      id: "duplicate",
      label: t("session.duplicate"),
      icon: "plus",
      run: () => void duplicateSession(detail.head.id, t("session.branch_failed")),
    },
    { id: "undo", label: t("session.undo"), icon: "undo", run: undoTurn },
    ...(detail.files.length > 0
      ? [{ id: "undo_all", label: t("session.undo_all"), run: () => void undoAll(detail.head.id) }]
      : []),
    { id: "inspect", label: t("session.insp.btn"), keys: INSPECT_KEY, run: () => setOverlay("inspect") },
    { id: "review", label: t("session.review.btn"), run: () => setOverlay("review") },
    { id: "export", label: t("session.export"), icon: "down", run: () => exportSession(detail) },
    {
      id: "archive",
      label: t("session.archive"),
      icon: "archive",
      run: () => archiveSession(detail.head.id, t("session.archived")),
    },
    { id: "exit", label: t("session.exit"), run: () => void endSession(detail), danger: true },
  ]);
  const headMenu = useActionMenu<SessionDetail>();

  return (
    <>
      <div class="pg-session" style="display:contents">
        <Show
          when={d()}
          fallback={
            <main class="page">
              <Show
                when={session.load() === "loading" && online()}
                fallback={
                  <Show
                    when={session.load() === "missing"}
                    fallback={
                      online() ? (
                        <ErrorCard what={t("session.what")} retry={session.retry} />
                      ) : (
                        <ErrorCard title={t("err.unreachable")} retry={session.retry} />
                      )
                    }
                  >
                    <div class="box" role="alert">
                      <div class="calm">
                        <span>{t("session.missing")}</span>
                      </div>
                    </div>
                  </Show>
                }
              >
                <div class="box" style="min-height:64px" />
                <div class="box" style="min-height:160px;margin-top:12px" />
              </Show>
            </main>
          }
        >
          {(detail) => (
            <div class="sess" classList={{ "with-panel": panelOpen() }}>
              <main class="s-col">
                <Show when={session.buffered() && !heldDismissed()}>
                  <div class="banner soft" role="status">
                    <span>{t("session.stream_buffered")}</span>
                    <span style="margin-left:auto" />
                    <button class="btn sm" type="button" onClick={completeAnswers}>
                      {t("session.stream_complete")}
                    </button>
                    <button class="btn ghost sm" type="button" onClick={() => setHeldDismissed(true)}>
                      {t("session.stream_keep")}
                    </button>
                  </div>
                </Show>
                <Show when={cut()}>
                  <div class="banner err" role="alert">
                    <span>{t("session.stream_cut")}</span>
                    <span style="margin-left:auto" />
                    <button class="btn sm" type="button" onClick={session.retry}>
                      {t("state.retry")}
                    </button>
                  </div>
                </Show>
                <Show when={items.failed() && online()}>
                  <ErrorCard what={t("doing.items_what")} retry={items.retry} />
                </Show>
                <header class="s-head" {...headMenu.on(detail())}>
                  <Show when={headMenu.menu()}>
                    {(m) => <ActionMenu at={m()} acts={headActs(m().of)} close={headMenu.close} />}
                  </Show>
                  <div class="s-title">
                    <a class="btn ghost icon s-back" href={href("/")} title={t("nav.view")}>
                      <Icon name="left" />
                    </a>
                    <span class={`st ${ST[detail().head.state]}`} />
                    <h1
                      title={t("session.rename_title")}
                      onDblClick={() => askRename(detail().head.id, detail().head.title)}
                    >
                      {sessionTitle(
                        {
                          title: plainTitle(detail().head.title),
                          ticket: row()?.ticket ?? null,
                          project: detail().head.project,
                        },
                        items(),
                        t("doing.untitled", { date: plainDate(row()?.started_at || Date.now() / 1000) }),
                      )}
                    </h1>
                    <span class="s-meta">
                      {[detail().head.project, detail().head.branch].filter(Boolean).join(" · ")}
                    </span>
                    <Show when={changes(detail())}>
                      {(c) => (
                        <button
                          class="btn ghost sm s-files"
                          type="button"
                          title={t("session.diff.title")}
                          onClick={openDiff}
                        >
                          {t("session.files_n", { n: c().files })}
                          <span class="plus">+{c().added}</span>
                          <span class="minus">−{c().removed}</span>
                        </button>
                      )}
                    </Show>
                    <ShowMe id={detail().head.id} tasks={detail().tasks} icon />
                    <Show when={budgetAlert(detail().head.budget_pct)}>
                      {(pct) => (
                        <span class={`s-budget ${budgetClass(pct())}`}>
                          {pct()} % {t("session.budget")}
                        </span>
                      )}
                    </Show>
                    <Show when={detail().head.state === "working"}>
                      <button
                        class="btn sm"
                        type="button"
                        title={t("session.stop_title")}
                        onClick={interrupt}
                      >
                        <Icon name="stop" />
                        <span class="txt-sm">{t("session.stop")}</span>
                      </button>
                    </Show>
                    <span class="s-more" ref={more}>
                      <button
                        class="btn icon"
                        type="button"
                        aria-haspopup="menu"
                        aria-expanded={menu()}
                        title={t("session.more")}
                        onClick={() => setMenu(!menu())}
                      >
                        <Icon name="more" />
                      </button>
                      <div class="s-dd" role="menu" hidden={!menu()} onClick={() => setMenu(false)}>
                        <For each={headActs(detail())}>
                          {(a) => (
                            <button
                              role="menuitem"
                              type="button"
                              classList={{ danger: !!a.danger }}
                              onClick={() => a.run()}
                            >
                              {a.label}
                              <Show when={a.keys}>
                                <kbd>{a.keys}</kbd>
                              </Show>
                            </button>
                          )}
                        </For>
                      </div>
                    </span>
                    <button
                      class="btn icon"
                      type="button"
                      title={t("session.panel_btn")}
                      onClick={() => setPanel(!panelOpen())}
                    >
                      <Icon name="panel" />
                    </button>
                  </div>
                </header>

                <div
                  class="feed"
                  ref={(el) => {
                    feed = el;
                    const grows = new ResizeObserver(follow);
                    grows.observe(el);
                    onCleanup(() => grows.disconnect());
                  }}
                  onMouseUp={grabSelection}
                >
                  <Show when={detail().head.state === "done" || detail().head.state === "failed"}>
                    <ExitCard d={detail()} />
                  </Show>
                  <Show when={detail().turns.length === 0 && detail().head.state === "working"}>
                    <Starting head={detail().head} />
                  </Show>
                  <Show when={detail().turns.length === 0}>
                    <Resume
                      project={detail().head.project}
                      checkout={detail().checkout}
                      exclude={detail().head.id}
                    />
                  </Show>
                  <For each={detail().turns}>
                    {(turn, i) => {
                      const view = (
                        <TurnView
                          turn={turn}
                          session={detail().head.id}
                          project={detail().head.project}
                          last={i() === detail().turns.length - 1}
                          waiting={detail().waiting}
                          pulse={detail().head.state === "waiting" ? null : (detail().pulse ?? null)}
                          back={detail().turns.length - i()}
                          turns={i() + 1}
                          subscription={subscribed(detail().head, detail().quota)}
                          step={row()?.step}
                        />
                      );
                      // Older turns are built when scrolled to: a long session opens on its last turns.
                      return i() < detail().turns.length - 2 ? <Lazy height={420}>{view}</Lazy> : view;
                    }}
                  </For>
                  <For each={shellRuns().filter((r) => r.session === detail().head.id)}>
                    {(r) => (
                      <div class="shell-run" style="padding:8px 16px">
                        <code class={r.code === 0 ? "" : "bad"}>! {r.command}</code>
                        <Show when={r.output}>
                          <pre style="white-space:pre-wrap;margin:4px 0">{r.output}</pre>
                        </Show>
                      </div>
                    )}
                  </For>
                  <PermissionCard d={detail()} />
                  <TicketQuestions d={detail()} />
                  <AskForm d={detail()} />
                  <Queued d={detail()} />
                </div>

                <Show when={picked()}>
                  <button class="btn pin-sel" type="button" onClick={pin}>
                    {t("session.pin")}
                  </button>
                </Show>
                <div class="dock">
                  <div class="dock-in">
                    <Show when={todosOpen()}>
                      <Todos todos={detail().todos} />
                    </Show>
                    <AskLine d={detail()} />
                    <SessionComposer d={detail()} onInterrupt={interrupt} />
                    <CostLine d={detail()} />
                  </div>
                </div>
              </main>
              <Show when={panelOpen()}>
                <div class="panel-veil" onClick={() => setPanel(false)} />
              </Show>
              <Panel d={detail()} open={panelOpen()} onClose={() => setPanel(false)} />
            </div>
          )}
        </Show>
      </div>
      <Show when={d()}>{(detail) => <Overlays d={detail()} mode={overlay()} onMode={setOverlay} />}</Show>
      <Show when={diffOpen() && d()}>
        {(detail) => (
          <Suspense>
            <Show when={diffOpen()}>
              {(ask) => <DiffPanel d={detail()} ask={ask()} onClose={() => setDiffOpen(null)} />}
            </Show>
          </Suspense>
        )}
      </Show>
      <Show when={sheet() === "model" && d()}>
        {(detail) => (
          <Suspense>
            <ModelSheet d={detail()} onClose={() => setSheet(null)} />
          </Suspense>
        )}
      </Show>
      <Show when={sheet() === "skills" && d()}>
        {(detail) => (
          <Suspense>
            <SkillsSheet d={detail()} onClose={() => setSheet(null)} />
          </Suspense>
        )}
      </Show>
      <Show when={sheet() === "mcp"}>
        <Suspense>
          <McpSheet onClose={() => setSheet(null)} />
        </Suspense>
      </Show>
      <Show when={sheet() === "accounts"}>
        <Suspense>
          <AccountsSheet onClose={() => setSheet(null)} />
        </Suspense>
      </Show>
      <Show when={sheet() === "sandbox" && d()}>
        {(detail) => (
          <Suspense>
            <SandboxSheet d={detail()} onClose={() => setSheet(null)} />
          </Suspense>
        )}
      </Show>
      <Show when={sheet() === "permissions" && d()}>
        {(detail) => (
          <Suspense>
            <PermissionsSheet d={detail()} onClose={() => setSheet(null)} />
          </Suspense>
        )}
      </Show>
      <Show when={sheet() === "hooks" && d()}>
        {(detail) => (
          <Suspense>
            <HooksSheet d={detail()} onClose={() => setSheet(null)} />
          </Suspense>
        )}
      </Show>
      <Show when={sheet() === "context" && d()}>
        {(detail) => (
          <Suspense>
            <ContextSheet d={detail()} onClose={() => setSheet(null)} />
          </Suspense>
        )}
      </Show>
      <Show when={sheet() === "memory" && d()}>
        {(detail) => (
          <Suspense>
            <MemorySheet d={detail()} onClose={() => setSheet(null)} />
          </Suspense>
        )}
      </Show>
      <Show when={previewPath()}>
        {(path) => (
          <Suspense>
            <Preview path={path()} onClose={() => setPreviewPath(null)} />
          </Suspense>
        )}
      </Show>
    </>
  );
}

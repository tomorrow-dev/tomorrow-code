import { createEffect, createMemo, createSignal, For, on, Show } from "solid-js";
import { refusal, send, state } from "../../data";
import type { CoreCommand } from "../../gen/CoreCommand";
import type { Effort } from "../../gen/Effort";
import type { Extensions } from "../../gen/Extensions";
import type { ImageSource } from "../../gen/ImageSource";
import type { Mate } from "../../gen/Mate";
import type { PermissionMode } from "../../gen/PermissionMode";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SessionState } from "../../gen/SessionState";
import type { SettingsDoc } from "../../gen/SettingsDoc";
import type { Todo } from "../../gen/Todo";
import { loadStrings, t } from "../../i18n";
import { AUTO_MODEL, modelPick, modelRows } from "../../models";
import { NEW_SESSION } from "../../nav";
import { getJson, http } from "../../net";
import { createResource } from "../../resource";
import { href, navigate } from "../../router";
import { Icon, ProviderLogo } from "../../shell/Icon";
import type { IconName } from "../../shell/icons";
import { cycleTheme, theme } from "../../theme";
import { composerInsert, dismissable, setComposerInsert, setKeysOpen, toast } from "../../ui";
import { levelOf } from "../../ui/Autonomy";
import { branchSession } from "./branch";
import { shellCommand, shellOutput } from "./context";
import { exitSession } from "./exit";
import { answerText, exportSession } from "./exportText";
import { Foot, UsageCard } from "./Foot";
import { panelAsk, setDiffOpen, setPanelAsk, setSheet, setShellRuns, shellRuns } from "./previewState";
import { renameSession } from "./rename";
import { parseSlash, SESSION_COMMANDS, SESSION_NOTES, SLASH_COMMANDS } from "./slash";
import { awaitModel } from "./store";

const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};

export function Team(props: { team: Mate[] }) {
  const [open, setOpen] = createSignal(false);
  const mates = () => props.team.filter((m) => m.parent !== null);
  const summary = createMemo(() => {
    const c = (s: SessionState) => mates().filter((m) => m.state === s).length;
    return [
      [c("working"), t("session.team.run")],
      [c("done"), t("session.team.done")],
      [c("queued"), t("session.team.wait")],
    ]
      .filter(([n]) => (n as number) > 0)
      .map(([n, l]) => `${n} ${l}`)
      .join(" · ");
  });
  return (
    <Show when={mates().length > 0}>
      <div class="team" classList={{ open: open() }}>
        <button class="head" type="button" aria-expanded={open()} onClick={() => setOpen(!open())}>
          <span class="label">
            {t("session.team")} <span class="n">{mates().length}</span>
          </span>
          <span class="team-sum">{summary()}</span>
          <Icon name="down" />
        </button>
        <For each={mates()}>
          {(m) => (
            <div class="mate">
              <span class={`st ${ST[m.state]}`} />
              <span class="who">{m.name}</span>
              <span class="what">{m.what}</span>
              <span class="num muted">{m.time ?? ""}</span>
            </div>
          )}
        </For>
      </div>
    </Show>
  );
}

/** Ctrl+T (Alt+T in a browser tab) over the input: the task list alone, as in Claude Code. */
export function Todos(props: { todos: Todo[] }) {
  const done = () => props.todos.filter((x) => x.state === "done").length;
  return (
    <div class="team open">
      <div class="head">
        <span class="label">
          {t("session.todos")} <span class="n">{`${done()}/${props.todos.length}`}</span>
        </span>
      </div>
      <For each={props.todos} fallback={<div class="mate muted">{t("session.plan.empty")}</div>}>
        {(x) => (
          <div class="mate">
            <span class={`st ${x.state === "done" ? "ok" : x.state === "working" ? "run" : "wait"}`} />
            <span class="what">{x.text}</span>
          </div>
        )}
      </For>
    </div>
  );
}

interface Option {
  label: string;
  note?: string;
  value: string;
  logo?: string;
}

/** Pill with a small popover, as in the mockup's input component. */
function Pill(props: {
  icon: IconName;
  title: string;
  options: Option[];
  value: string;
  onPick: (o: Option) => void;
  /** Replaces the label of the pill, for a pill that merges two choices. */
  shown?: string;
  /** Marks as chosen every option it accepts, instead of the one matching `value`. */
  chosen?: (o: Option) => boolean;
}) {
  const [open, setOpen] = createSignal(false);
  let root: HTMLSpanElement | undefined;
  dismissable(
    () => root,
    open,
    () => setOpen(false),
  );
  const current = () => props.options.find((o) => o.value === props.value) ?? props.options[0];
  return (
    <span ref={root} style="position:relative;display:inline-flex">
      <button class="pill" type="button" title={props.title} onClick={() => setOpen(!open())}>
        <Show when={current()?.logo} fallback={<Icon name={props.icon} />}>
          <ProviderLogo provider={current()?.logo ?? ""} />
        </Show>
        <span>{props.shown ?? current()?.label}</span>
        <Icon name="down" class="chev" />
      </button>
      <div class="cmp-pop" role="listbox" hidden={!open()} style="left:0;bottom:calc(100% + 6px);top:auto">
        <For each={props.options}>
          {(o) => (
            <div
              class="opt"
              role="option"
              aria-selected={props.chosen ? props.chosen(o) : o.value === props.value}
              onMouseDown={(e) => {
                e.preventDefault();
                setOpen(false);
                props.onPick(o);
              }}
            >
              <Show when={o.logo}>
                <ProviderLogo provider={o.logo ?? ""} />
              </Show>
              <span class="l">{o.label}</span>
              <Show when={o.note}>
                <small>{o.note}</small>
              </Show>
              <Show when={props.chosen ? props.chosen(o) : o.value === props.value}>
                <Icon name="check" class="ck" />
              </Show>
            </div>
          )}
        </For>
      </div>
    </span>
  );
}

/** Sessions whose owner confirmed the bypass mode here, asked once each. */
const bypassConfirmed = new Set<string>();

/** Steer the turn at its next safe point, or wait for its end. */
type SendMode = "steer" | "queue";

export function SessionComposer(props: { d: SessionDetail; onInterrupt: () => void }) {
  const [text, setText] = createSignal("");
  // The session says its effort, whoever changed it; the pick shows until it does.
  const [picked, setEffort] = createSignal<string | null>(null);
  const effort = () => props.d.head.effort ?? picked() ?? "auto";
  const efforts = (): Option[] =>
    ["auto", "low", "medium", "high", "xhigh", "max"].map((e) => ({ label: e, value: e }));
  const cyclePermission = () => {
    const order: PermissionMode[] = ["ask", "accept_edits", "plan", "auto"];
    const next = order[(order.indexOf(props.d.head.permission) + 1) % order.length] ?? "ask";
    void send({ cmd: "set_permission", id: id(), mode: next });
  };
  const [mode, setMode] = createSignal<SendMode>("steer");
  /** Model, account, permissions, effort and the send mode, under « … ». */
  const [extra, setExtra] = createSignal(false);
  const [usage, setUsage] = createSignal(false);
  let field: HTMLTextAreaElement | undefined;
  let fileInput: HTMLInputElement | undefined;
  const [images, setImages] = createSignal<{ n: number; image: ImageSource }[]>([]);
  let imageCount = 0;
  const [mentions, setMentions] = createSignal<{ label: string; ins: string }[]>([]);
  let mentionSeq = 0;
  /** `@` word under the cursor: the files of the project, from the host. */
  const mention = () => {
    const f = field;
    const mine = ++mentionSeq;
    if (!f) return;
    if (!/(^|\s)@[^\s]*$/.test(f.value.slice(0, f.selectionStart))) return setMentions([]);
    void Promise.all([loadStrings("composer"), import("../view/assist")]).then(async ([, a]) => {
      const found = await a.complete(f, props.d.head.project ?? "");
      if (mine === mentionSeq) setMentions(found.map((x) => ({ label: x.label, ins: x.ins })));
    });
  };
  const pickMention = (ins: string) => {
    const f = field;
    setMentions([]);
    if (!f) return;
    void import("../view/assist").then((a) => {
      const next = a.insert(f, ins);
      if (!next) return;
      setText(next.text);
      queueMicrotask(() => {
        f.focus();
        f.setSelectionRange(next.pos, next.pos);
      });
    });
  };
  /** An image pasted, dropped or picked: its `[Image #n]` chip goes in the input and the data goes with the prompt. */
  const addImages = (list: Iterable<File>) => {
    for (const file of list) {
      if (!file.type.startsWith("image/")) continue;
      const n = ++imageCount;
      void file.arrayBuffer().then((buf) => {
        let bin = "";
        for (const b of new Uint8Array(buf)) bin += String.fromCharCode(b);
        setImages((all) => [
          ...all,
          { n, image: { type: "base64", media_type: file.type, data: btoa(bin) } },
        ]);
        setText((v) => `${v}${v && !v.endsWith(" ") ? " " : ""}[Image #${n}] `);
        field?.focus();
      });
    }
  };
  const [extensions, { refetch: refetchExtensions }] = createResource(
    () => props.d.head.project,
    (p) => getJson<Extensions>(`/api/extensions?p=${encodeURIComponent(p ?? "")}`),
  );
  /** The `/` menu: the commands of the web, the session commands the host reads, the enabled skills. */
  const slashMenu = () => {
    const m = /^\/([a-z-]*)$/.exec(text());
    if (!m) return [];
    const listed = props.d.commands;
    const skills = listed.length
      ? listed.map((c) => ({
          name: c.name,
          note: [
            c.summary,
            c.tokens != null ? `${c.tokens} tok` : "",
            c.fork_tokens != null ? `fork ${c.fork_tokens} tok` : "",
            c.shown && c.shown !== "on" ? c.shown : "",
          ]
            .filter(Boolean)
            .join(" · "),
        }))
      : (extensions()?.items ?? [])
          .filter((x) => x.kind === "skill" && x.enabled)
          .map((x) => ({ name: x.name, note: x.description }));
    const all = [
      ...SLASH_COMMANDS.map((name) => ({ name, note: "" })),
      ...SESSION_COMMANDS.map((name) => ({ name, note: SESSION_NOTES[name] })),
      ...skills,
    ];
    return all.filter((c) => c.name.startsWith(m[1] ?? "")).slice(0, 8);
  };
  const id = () => props.d.head.id;
  createEffect(on(id, (session) => void send({ cmd: "session", session, command: { type: "commands" } })));
  createEffect(
    on(
      id,
      (session) => void send({ cmd: "session", session, command: { type: "history", everywhere: false } }),
    ),
  );
  createEffect(
    on(
      () => props.d.head.state,
      () => void send({ cmd: "session", session: id(), command: { type: "title" } }),
    ),
  );

  const store = (k: string): string | null => {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  };
  const keep = (k: string, v: string) => {
    try {
      if (v) localStorage.setItem(k, v);
      else localStorage.removeItem(k);
    } catch {
      /* storage unavailable */
    }
  };
  const draftKey = () => `tmrw.draft.${id()}`;
  const history = (): string[] => {
    try {
      return JSON.parse(store("tmrw.prompts") ?? "[]") as string[];
    } catch {
      return [];
    }
  };
  let walk = -1;
  let walkDraft = "";
  const remember = (value: string) => {
    const kept = [value, ...history().filter((x) => x !== value)].slice(0, 100);
    keep("tmrw.prompts", JSON.stringify(kept));
    walk = -1;
    keep(draftKey(), "");
  };
  /** ↑/↓ on a first or last line walks the prompts already sent. */
  const walkHistory = (dir: 1 | -1) => {
    const past = history();
    const next = walk + dir;
    if (next < -1 || next >= past.length) return false;
    if (walk === -1) walkDraft = text();
    walk = next;
    setText(walk === -1 ? walkDraft : (past[walk] ?? ""));
    return true;
  };
  setText(store(draftKey()) ?? "");
  createEffect(() => {
    const insert = composerInsert();
    if (insert === null) return;
    setComposerInsert(null);
    setText(insert);
    queueMicrotask(() => field?.focus());
  });

  /** Ctrl-G (or Ctrl-X Ctrl-E): the input grows into a full-screen editor; again or Esc shrinks it. */
  const [big, setBig] = createSignal(false);
  let ctrlX = false;

  /** Ctrl-R: the prompts already sent that contain what was typed, newest first; Ctrl-R again
   * goes further back, Esc puts the typed text back. */
  const [search, setSearch] = createSignal<{ query: string; at: number; found: string[] } | null>(null);
  const searchHistory = () => {
    const now = search();
    const query = now?.query ?? text();
    const found = now?.found ?? history().filter((h) => h.toLowerCase().includes(query.toLowerCase()));
    if (!found.length) return setSearch({ query, at: -1, found });
    const at = now ? (now.at + 1) % found.length : 0;
    setSearch({ query, at, found });
    setText(found[at] ?? query);
  };

  /** ↑ on an empty input takes the last queued prompt back to edit it; Alt-↑ moves it first. */
  const recall = (alt: boolean) => {
    const last = props.d.queued[props.d.queued.length - 1];
    if (!last) return false;
    if (alt) {
      void send({ cmd: "session", session: id(), command: { type: "unqueue", id: last.id, to: 0 } });
      return true;
    }
    void send({ cmd: "session", session: id(), command: { type: "unqueue", id: last.id } });
    setText(last.text);
    return true;
  };

  const models = (): Option[] =>
    modelRows(props.d.models, props.d.head.model).map((m) => ({ label: m.name, value: m.name }));
  const accounts = (): Option[] =>
    state.accounts.map((a) => ({
      label: a.name,
      value: a.id,
      logo: a.provider,
      note:
        a.usage.kind === "subscription"
          ? `${a.usage.window_5h} % ${t("session.of5h")}`
          : a.usage.kind === "api"
            ? `${(a.usage.spent_cents / 100).toFixed(2)} $`
            : `${a.usage.used}/${a.usage.limit}`,
    }));
  /** The account in use, said only when there is a choice between several. */
  const accountLabel = () =>
    state.accounts.length > 1 ? (accounts().find((o) => o.value === props.d.head.account)?.label ?? "") : "";
  const autoOff = (): string | null => {
    const why = props.d.head.auto_unavailable;
    return why ? t("session.perm.auto_off", { why: t(`session.perm.why.${why}`) }) : null;
  };
  const perms = (): Option[] => [
    { label: t("session.perm.ask"), note: t("session.perm.ask_note"), value: "ask" },
    {
      label: t("session.perm.accept_edits"),
      note: t("session.perm.accept_edits_note"),
      value: "accept_edits",
    },
    { label: t("session.perm.auto"), note: autoOff() ?? t("session.perm.auto_note"), value: "auto" },
    { label: t("session.perm.plan"), note: t("session.perm.plan_note"), value: "plan" },
    { label: t("session.perm.bypass"), note: t("session.perm.bypass_note"), value: "bypass" },
  ];
  // The auto mode is accepted once, in `autoMode.accepted` of the user's settings, as Shift+Tab does.
  const [consent, setConsent] = createSignal(false);
  /** The daemon refused the model picked here: said beside the picker. */
  const [modelError, setModelError] = createSignal<string | null>(null);
  // Bypass is confirmed once per session.
  const [bypassAsk, setBypassAsk] = createSignal(false);
  const setPermission = (mode: PermissionMode) => {
    void send({ cmd: "set_permission", id: id(), mode });
    const label = perms().find((o) => o.value === mode)?.label ?? mode;
    toast(t("session.t.perm", { name: label }), { ms: 1800 });
  };
  const autoAccepted = async (): Promise<boolean> => {
    const res = await http("/api/settings?scope=global");
    if (!res.ok) return false;
    const doc = (await res.json()) as SettingsDoc;
    const value = doc.sections.flatMap((s) => s.items).find((s) => s.key === "autoMode.accepted")?.value;
    return value?.t === "bool" && value.v;
  };
  const pickPermission = async (mode: PermissionMode) => {
    if (mode === "auto") {
      const off = autoOff();
      if (off) return toast(off, { ms: 4000 });
      if (!(await autoAccepted())) return setConsent(true);
    }
    if (mode === "bypass" && !bypassConfirmed.has(id())) return setBypassAsk(true);
    setPermission(mode);
  };
  const acceptBypass = () => {
    setBypassAsk(false);
    bypassConfirmed.add(id());
    setPermission("bypass");
  };
  const acceptAuto = async () => {
    setConsent(false);
    await send({
      cmd: "set_setting",
      scope: "global",
      key: "autoMode.accepted",
      value: { t: "bool", v: true },
    });
    setPermission("auto");
  };

  /** `!command`: runs in the folder of the session; the model hears of it with the next prompt. */
  const runShell = async (command: string) => {
    const res = await http(`/api/v1/sessions/${encodeURIComponent(id())}/shell`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ command }),
    }).catch(() => null);
    if (!res?.ok) return;
    const reply = (await res.json()) as { code: number | null; stdout: string; stderr: string };
    setShellRuns([...shellRuns(), { session: id(), command, code: reply.code, output: shellOutput(reply) }]);
  };

  /** `/copy [n]`: the answer `n` turns back, 1 the last one, in the clipboard. */
  const copyAnswer = async (n: number) => {
    const text = props.d.turns.map(answerText).filter(Boolean).at(-n);
    if (!text) return toast(t("session.copy_none"), { ms: 3000 });
    await navigator.clipboard.writeText(text);
    toast(t("session.copied"), { ms: 1800 });
  };
  /** `/t <text>`: a ticket in the backlog of the session's project. */
  const addTicket = async (title: string) => {
    if (await send({ cmd: "create_ticket", project: props.d.head.project, title, objective: null }))
      toast(t("session.ticket_added", { title }), { ms: 2500 });
  };

  const submit = (strict = false) => {
    const value = text().trim();
    if (!value) return field?.focus();
    remember(value);
    const h = props.d.head;
    const shell = shellCommand(value);
    if (shell) {
      void runShell(shell);
      setText("");
      if (field) field.style.height = "";
      return;
    }
    const slash = parseSlash(value, {
      cost: `${t("session.cost")} ${h.cost}`,
      help: t("session.slash.help"),
      usage: t("session.slash.usage"),
    });
    if (slash) {
      if ("fresh" in slash) navigate(NEW_SESSION.path);
      else if ("panel" in slash) {
        setPanelAsk(panelAsk() + 1);
        toast(`${h.model} · ${h.permission} · ${t("session.context_pct")} ${h.context_pct} %`, { ms: 4000 });
      } else if ("config" in slash) navigate(href("/reglages", h.project));
      else if ("go" in slash) navigate(href(slash.go, h.project));
      else if ("export" in slash) exportSession(props.d);
      else if ("copy" in slash) void copyAnswer(slash.copy);
      else if ("theme" in slash) {
        cycleTheme();
        toast(`${t("session.theme")} ${theme()}`, { ms: 1800 });
      } else if ("keys" in slash) setKeysOpen(true);
      else if ("ticket" in slash) void addTicket(slash.ticket);
      else if ("stop" in slash) void send({ cmd: "pause_session", id: id() });
      else if ("exit" in slash) exitSession(props.d);
      else if ("branch" in slash) void branchSession(id(), slash.branch, slash.turns);
      else if ("rename" in slash) void renameSession(id(), slash.rename);
      else if ("find" in slash) {
        const q = slash.find.toLowerCase();
        const found = state.sessions
          .filter((s) => s.id !== id())
          .sort((a, b) => b.started_at - a.started_at)
          .find((s) => s.id.startsWith(q) || s.title.toLowerCase().includes(q));
        if (found) navigate(`/session?s=${found.id}`);
        else toast(t("session.resume_none"), { ms: 4000 });
      } else if ("command" in slash) {
        void send({ cmd: "session", session: id(), command: slash.command });
        if (slash.diff) setDiffOpen(true);
        if (slash.open) setPanelAsk(panelAsk() + 1);
        if (slash.sheet) setSheet(slash.sheet);
      } else if ("sheet" in slash) {
        setSheet(slash.sheet);
      } else if ("prompt" in slash) {
        void send({
          cmd: "session",
          session: id(),
          command: { type: "prompt", text: slash.prompt, images: [] },
        });
      } else toast(slash.say, { ms: 4000 });
      setText("");
      if (field) field.style.height = "";
      return;
    }
    const cut = [...props.d.turns].pop()?.blocks.some((b) => b.block === "interrupted");
    const letter = { r: "resume", u: "undo", s: "stop_background" } as const;
    if (cut && value in letter) {
      void send({ cmd: "session", session: id(), command: { type: letter[value as keyof typeof letter] } });
      setText("");
      if (field) field.style.height = "";
      return;
    }
    if (value === "/usage") {
      setUsage(!usage());
      setText("");
      return;
    }
    const queue = strict || mode() === "queue";
    const sent = images()
      .filter((x) => value.includes(`[Image #${x.n}]`))
      .map((x) => x.image);
    const mentionsResource = /(^|\s)@[^\s:]+:\S/.test(value);
    void (
      mentionsResource ? import("../view/assist").then((a) => a.resourceBlocks(value)) : Promise.resolve(null)
    ).then((prepared) =>
      send({
        cmd: "session",
        session: id(),
        command: {
          type: "enqueue",
          text: value,
          after_turn: queue,
          ...(prepared ? { prepared } : {}),
          ...(sent.length ? { images: sent } : {}),
        },
      }),
    );
    setImages([]);
    setText("");
    if (field) field.style.height = "";
    toast(
      props.d.head.state !== "working"
        ? t("session.sent")
        : queue
          ? t("session.sent_queue")
          : t("session.sent_steer"),
    );
  };

  return (
    <form
      class="cmp below"
      novalidate
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        addImages(e.dataTransfer?.files ?? []);
      }}
    >
      <Show when={usage()}>
        <UsageCard quota={props.d.quota ?? []} />
      </Show>
      <Show when={slashMenu().length > 0}>
        <div class="cmp-pop" role="listbox" style="left:0;bottom:calc(100% + 6px);top:auto">
          <For each={slashMenu()}>
            {(c) => (
              <div
                class="opt"
                role="option"
                aria-selected="false"
                onMouseDown={(e) => {
                  e.preventDefault();
                  setText(`/${c.name} `);
                  field?.focus();
                }}
              >
                <span class="l">/{c.name}</span>
                <Show when={c.note}>
                  <small>{c.note}</small>
                </Show>
              </div>
            )}
          </For>
        </div>
      </Show>
      <Show when={mentions().length > 0}>
        <div class="cmp-pop" role="listbox" style="left:0;bottom:calc(100% + 6px);top:auto">
          <For each={mentions()}>
            {(m) => (
              <div
                class="opt"
                role="option"
                aria-selected="false"
                onMouseDown={(e) => {
                  e.preventDefault();
                  pickMention(m.ins);
                }}
              >
                <span class="l">{m.label}</span>
              </div>
            )}
          </For>
        </div>
      </Show>
      <Show when={search()}>
        {(q) => (
          <p class="cmp-search txt-sm">
            {q().found.length
              ? t("cmp.search", { query: q().query, n: q().at + 1, total: q().found.length })
              : t("cmp.search_none", { query: q().query })}
          </p>
        )}
      </Show>
      <Show when={extensions.error}>
        <small class="txt-sm" role="alert" style="color:var(--warn)">
          {t("session.extensions_failed")}{" "}
          <button class="linkish" type="button" onClick={() => void refetchExtensions()}>
            {t("state.retry")}
          </button>
        </small>
      </Show>
      <textarea
        ref={field}
        classList={{ "cmp-big": big() }}
        rows="2"
        placeholder={t("session.placeholder")}
        aria-label={t("cmp.aria")}
        value={text()}
        onInput={(e) => {
          setText(e.currentTarget.value);
          walk = -1;
          keep(draftKey(), e.currentTarget.value);
          mention();
          if (!big()) {
            e.currentTarget.style.height = "auto";
            e.currentTarget.style.height = `${Math.min(e.currentTarget.scrollHeight, 240)}px`;
          }
        }}
        onPaste={(e) => {
          const pasted = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith("image/"));
          if (pasted.length) {
            e.preventDefault();
            addImages(pasted);
          }
        }}
        onKeyDown={(e) => {
          const first = mentions()[0];
          if (first && (e.key === "Tab" || e.key === "Enter") && !e.shiftKey) {
            e.preventDefault();
            return pickMention(first.ins);
          }
          if (e.key === "Escape" && first) {
            e.stopPropagation();
            return setMentions([]);
          }
          if (e.ctrlKey && (e.key === "g" || (e.key === "e" && ctrlX))) {
            e.preventDefault();
            ctrlX = false;
            setBig(!big());
            return queueMicrotask(() => field?.focus());
          }
          ctrlX = e.ctrlKey && e.key === "x" && !field?.selectionStart && !field?.selectionEnd;
          if (big() && e.key === "Escape") {
            e.stopPropagation();
            return setBig(false);
          }
          if (e.ctrlKey && e.key === "r") {
            e.preventDefault();
            return searchHistory();
          }
          const searching = search();
          if (searching && e.key === "Escape") {
            e.stopPropagation();
            setText(searching.query);
            return setSearch(null);
          }
          if (searching) setSearch(null);
          if (e.key === "Escape" && props.d.head.state === "working") {
            e.stopPropagation();
            return props.onInterrupt();
          }
          if (e.ctrlKey && (e.key === "l" || e.key === "s")) {
            e.preventDefault();
            if (e.key === "s") keep(draftKey(), text());
            else {
              setText("");
              keep(draftKey(), "");
            }
          } else if (e.key === "Tab" && e.shiftKey) {
            e.preventDefault();
            cyclePermission();
          } else if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            submit(e.altKey);
          } else if (e.key === "ArrowUp" && (e.altKey || text() === "") && recall(e.altKey)) {
            e.preventDefault();
          } else if (
            (e.key === "ArrowUp" &&
              !e.altKey &&
              !text()
                .slice(0, field?.selectionStart ?? 0)
                .includes("\n") &&
              walkHistory(1)) ||
            (e.key === "ArrowDown" &&
              walk >= 0 &&
              !text()
                .slice(field?.selectionEnd ?? 0)
                .includes("\n") &&
              walkHistory(-1))
          ) {
            e.preventDefault();
          }
        }}
      />
      <Show when={extra()}>
        <div class="cmp-bar cmp-extra">
          <button class="ib" type="button" title={t("cmp.attach")} onClick={() => fileInput?.click()}>
            <Icon name="clip" />
          </button>
          <input
            type="file"
            accept="image/*"
            multiple
            hidden
            ref={fileInput}
            onChange={(e) => {
              addImages(e.currentTarget.files ?? []);
              e.currentTarget.value = "";
            }}
          />
          <Pill
            icon="bot"
            title={t("session.pill.model")}
            options={models()}
            value={props.d.head.model}
            onPick={(o) => {
              if (o.value === props.d.head.model) return;
              setModelError(null);
              if (o.value === AUTO_MODEL) toast(t("session.t.model", { model: AUTO_MODEL }));
              else awaitModel(id(), props.d.head.model);
              for (const command of modelPick(id(), props.d.head.model, o.value, null))
                void refusal(command).then((why) => {
                  if (why?.startsWith("unknown model"))
                    setModelError(t("session.model_unknown", { name: o.value }));
                });
            }}
          />
          <Show when={modelError()}>
            <small role="alert" style="color:var(--warn);align-self:center">
              {modelError()}
            </small>
          </Show>
          <a
            class="pill-b prof-chip"
            href={href("/permissions", props.d.head.project ?? "")}
            title={t("lvl.title")}
          >
            {t(`lvl.${levelOf(props.d.head.project ?? "")}`)}
          </a>
          <Pill
            icon="lock"
            title={t("session.pill.perm")}
            options={perms()}
            value={props.d.head.permission}
            onPick={(o) => void pickPermission(o.value as PermissionMode)}
          />
          <Pill
            icon="user"
            title={`${t("cmp.pill.account")} · ${t("session.pill.effort")}`}
            options={[
              ...accounts().map((o) => ({ ...o, value: `account:${o.value}` })),
              ...efforts().map((o) => ({ ...o, value: `effort:${o.value}` })),
            ]}
            value=""
            shown={[accountLabel(), effort()].filter(Boolean).join(" · ")}
            chosen={(o) => o.value === `account:${props.d.head.account}` || o.value === `effort:${effort()}`}
            onPick={(o) => {
              const [kind, value = ""] = o.value.split(/:(.*)/s);
              if (kind === "account") {
                void send({ cmd: "set_session_account", id: id(), account: value });
                toast(t("session.t.account", { name: o.label }));
                return;
              }
              setEffort(value);
              void send({
                cmd: "session",
                session: id(),
                command:
                  value === "auto" ? { type: "auto_effort" } : { type: "effort", effort: value as Effort },
              });
            }}
          />
          <span class="sp" />
          <Show when={props.d.head.state === "working"}>
            <div class="seg sm" role="group" aria-label={t("session.send_mode")}>
              <button type="button" aria-pressed={mode() === "steer"} onClick={() => setMode("steer")}>
                {t("session.mode.steer")}
              </button>
              <button type="button" aria-pressed={mode() === "queue"} onClick={() => setMode("queue")}>
                {t("session.mode.queue")}
              </button>
            </div>
            <button class="btn" type="button" onClick={() => submit(true)}>
              {t("session.enqueue")}
            </button>
          </Show>
        </div>
      </Show>
      <Show when={consent()}>
        <div class="cmp-pop" role="dialog" style="left:0;bottom:calc(100% + 6px);top:auto;max-width:28rem">
          <strong>{t("session.perm.consent_title")}</strong>
          <p>{t("session.perm.consent")}</p>
          <button class="pill" type="button" onClick={() => void acceptAuto()}>
            {t("session.perm.accept")}
          </button>
          <button class="pill" type="button" onClick={() => setConsent(false)}>
            {t("session.perm.refuse")}
          </button>
        </div>
      </Show>
      <Show when={bypassAsk()}>
        <div class="cmp-pop" role="dialog" style="left:0;bottom:calc(100% + 6px);top:auto;max-width:28rem">
          <strong>{t("session.perm.bypass_title")}</strong>
          <p>{t("session.perm.bypass_consent")}</p>
          <button class="pill" type="button" onClick={acceptBypass}>
            {t("session.perm.accept")}
          </button>
          <button class="pill" type="button" onClick={() => setBypassAsk(false)}>
            {t("session.perm.refuse")}
          </button>
        </div>
      </Show>
      <div class="cmp-bar">
        <button
          class="ib"
          type="button"
          aria-expanded={extra()}
          title={t("session.more_opts")}
          onClick={() => setExtra(!extra())}
        >
          <Icon name="more" />
        </button>
        <span class="sp" />
        <button class="btn primary icon send" type="submit" title={t("cmp.send")}>
          <Icon name="up" />
        </button>
      </div>
      <Foot d={props.d} />
    </form>
  );
}

/** The prompts that wait, each in full at the bottom of the feed, greyed until they are sent. */
export function Queued(props: { d: SessionDetail }) {
  const id = () => props.d.head.id;
  const act = (command: CoreCommand) => void send({ cmd: "session", session: id(), command });
  return (
    <For each={props.d.queued}>
      {(q, i) => (
        <div class="queued">
          <div class="you">{q.text}</div>
          <div class="you-meta">
            {q.after_turn ? t("session.after_turn") : t("session.queued")}
            <Show when={i() > 0}>
              {" · "}
              <button class="linkish" type="button" onClick={() => act({ type: "unqueue", id: q.id, to: 0 })}>
                {t("session.queue.first")}
              </button>
            </Show>
            {" · "}
            <button class="linkish" type="button" onClick={() => act({ type: "unqueue", id: q.id })}>
              {t("session.queue.drop")}
            </button>
          </div>
        </div>
      )}
    </For>
  );
}

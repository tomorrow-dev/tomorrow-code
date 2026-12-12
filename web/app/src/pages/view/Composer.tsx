import {
  createEffect,
  createMemo,
  createSignal,
  For,
  lazy,
  onCleanup,
  onMount,
  Show,
  Suspense,
} from "solid-js";
import { createStore } from "solid-js/store";
import { ask, send, state } from "../../data";
import { isProject, planName, projectName } from "../../format";
import type { Autonomy } from "../../gen/Autonomy";
import type { Effort } from "../../gen/Effort";
import type { HostRoute } from "../../gen/HostRoute";
import type { Reply } from "../../gen/Reply";
import type { TrustScreen } from "../../gen/TrustScreen";
import { loadStrings, t } from "../../i18n";
import { effortName } from "../../models";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { navigate, project } from "../../router";
import { Icon, ProviderLogo } from "../../shell/Icon";
import type { IconName } from "../../shell/icons";
import { toast } from "../../ui";
import { LEVELS } from "../../ui/Autonomy";
import { launch } from "./launch";
import type { Attached } from "./tray";
import "./composer.css";

const Tray = {
  Files: lazy(() => import("./tray").then((m) => ({ default: m.Files }))),
  Recording: lazy(() => import("./tray").then((m) => ({ default: m.Recording }))),
  Drop: lazy(() => import("./tray").then((m) => ({ default: m.Drop }))),
};

const Trust = lazy(() => loadStrings("session").then(() => import("../session/Trust")));

const WS = "workspace";
const AUTONOMY: Autonomy[] = ["cautious", "balanced", "autonomous"];
const WT_NEW = 1;
const EFFORTS: Effort[] = ["low", "medium", "high", "max"];

interface Option {
  label: string;
  note?: string;
  icon?: IconName;
  logo?: string;
}
interface PillDef {
  id: string;
  icon: IconName;
  title: string;
  options: Option[];
}

const short = (name: string) => name.split(" :")[0]?.split(" (")[0] ?? name;
const WORKSPACE = /tous les projets|workspace|partout|chaque projet|all projects|everywhere/i;

type Answer = { text: string; reply: Reply; original: string } | null;

const fresh = () => ({ proj: 0, obj: 0, level: 1, acc: 0, host: 0, model: 0, effort: 0, wt: 0, when: 0 });
/** Choices of the input, shared with the "New session" page which reads them for its summary line. */
export const [pick, setPick] = createStore(fresh());
/** The host the new session starts on; "" lets the daemon route it. */
export const [host, setHost] = createSignal("");
/** Where a session of the chosen project would start: the hosts and their free places. */
export const [route, setRoute] = createSignal<HostRoute | null>(null);

/** One input for the home and « New session »: the project and the text in view, every other choice in one menu. */
export function Composer(props: { variant?: "home" | "new"; seed?: () => string }) {
  const isNew = () => props.variant === "new";
  const [text, setText] = createSignal(props.seed?.() ?? "");
  /** Depth picked with Meta+D; `null` lets the core choose from the text. */
  const [deep, setDeep] = createSignal<boolean | null>(null);
  const [pop, setPop] = createSignal<{
    for: string;
    items: (Option & { i: number; active: boolean; grp?: string; pid: string; ins?: string })[];
    left: number;
  } | null>(null);
  const [popSel, setPopSel] = createSignal(0);
  const [answer, setAnswer] = createSignal<Answer>(null);
  const [trust, setTrust] = createSignal<{
    screen: TrustScreen;
    answer: (yes: boolean, project?: string) => void;
  } | null>(null);
  const [files, setFiles] = createSignal<Attached[]>([]);
  const [drag, setDrag] = createSignal(false);
  const [rec, setRec] = createSignal<number | null>(null);
  let stopDictation: (() => void) | undefined;
  let acSeq = 0;
  let form: HTMLFormElement | undefined;
  let field: HTMLTextAreaElement | undefined;
  let fileInput: HTMLInputElement | undefined;
  let moreButton: HTMLButtonElement | undefined;

  const projectOption = (id: string): Option => ({ label: projectName(id) });
  const projects = createMemo<{ id: string; opt: Option }[]>(() =>
    isNew()
      ? state.projects.map((p) => ({ id: p.id, opt: projectOption(p.id) }))
      : [
          { id: "", opt: { label: t("cmp.deduced"), note: t("cmp.deduced_note"), icon: "wand" } },
          ...state.projects.map((p) => ({ id: p.id, opt: projectOption(p.id) })),
          {
            id: WS,
            opt: { label: t("cmp.workspace"), note: t("cmp.workspace_note"), icon: "layers" as const },
          },
        ],
  );
  const scopedIndex = () =>
    Math.max(
      0,
      projects().findIndex((p) => isProject(p.id, project())),
    );
  const selectedProject = () => projects()[pick.proj]?.id ?? "";

  const guessed = createMemo(() => {
    const value = text().trim().toLowerCase();
    if (!value) return "";
    if (WORKSPACE.test(value)) return WS;
    return state.projects.find((p) => value.includes(projectName(p.id).toLowerCase()))?.id ?? "";
  });
  const projNow = () => selectedProject() || guessed() || project();
  const target = () => state.projects.find((p) => p.id === projNow());

  const [routed] = createResource(
    () => target()?.path,
    (path) => getJson<HostRoute>(`/api/route?p=${encodeURIComponent(path)}`).catch(() => null),
  );
  createEffect(() => {
    const r = routed() ?? null;
    setRoute(r);
    setPick("host", 0);
    setHost("");
  });

  const objectives = createMemo<Option[]>(() => [
    { label: t("cmp.obj_none"), note: t("cmp.obj_none_note") },
    ...state.objectives
      .filter((o) => o.project === projNow() && o.done < o.total)
      .map((o) => ({ label: short(o.name), note: `${o.done}/${o.total}` })),
  ]);
  const accounts = createMemo<Option[]>(() => [
    { label: t("cmp.acc_auto"), note: "Router" },
    ...state.accounts.map((a) => ({ label: a.name, note: planName(a.plan), logo: a.provider })),
  ]);
  const hosts = createMemo<Option[]>(() => [
    { label: t("cmp.host_auto"), note: route()?.host === "local" ? t("cmp.host_local") : route()?.host },
    ...(route()?.places ?? []).map((p) => ({
      label: p.host === "local" ? t("cmp.host_local") : p.host,
      note: p.online ? t("cmp.host_free", { n: p.free }) : t("cmp.host_offline"),
    })),
  ]);
  const projectPill = (): PillDef => ({
    id: "proj",
    icon: "folder",
    title: t("cmp.pill.project"),
    options: projects().map((p) => p.opt),
  });
  /** Everything but the project, under one menu: each line opens its own choices. */
  const more = createMemo<PillDef[]>(() => [
    { id: "obj", icon: "target", title: t("cmp.pill.goal"), options: objectives() },
    {
      id: "level",
      icon: "shield",
      title: t("cmp.pill.autonomy"),
      options: LEVELS.map((l) => ({ label: t(`lvl.${l}`), note: t(`lvl.${l}_note`) })),
    },
    { id: "acc", icon: "user", title: t("cmp.pill.account"), options: accounts() },
    ...((route()?.places.length ?? 0) > 1
      ? [{ id: "host", icon: "server" as const, title: t("cmp.pill.host"), options: hosts() }]
      : []),
    {
      id: "model",
      icon: "bot",
      title: t("cmp.more.model"),
      options: [
        { label: t("cmp.more.router") },
        { label: "opus-5.5" },
        { label: "sonnet-5.5" },
        { label: "gpt-5.3-codex" },
      ],
    },
    {
      id: "effort",
      icon: "gauge",
      title: t("cmp.more.effort"),
      options: [t("cmp.more.adaptive"), ...EFFORTS.map(effortName)].map((label) => ({ label })),
    },
    {
      id: "wt",
      icon: "branch",
      title: t("cmp.more.worktree"),
      options: [t("cmp.more.wt_current"), t("cmp.more.wt_new")].map((label) => ({ label })),
    },
    {
      id: "when",
      icon: "calendar",
      title: t("cmp.more.when"),
      options: [{ label: t("cmp.more.now") }, { label: t("cmp.more.night") }, { label: t("cmp.more.after") }],
    },
  ]);
  const ACTIONS: Option[] = [
    { label: t("cmp.attach"), icon: "clip" },
    { label: t("cmp.mic"), icon: "mic" },
  ];

  /** The project in scope with its own level of autonomy; on « New session » the first project otherwise. */
  const levelOf = (id: string) => {
    const p = state.projects.find((x) => x.id === id);
    return p ? Math.max(0, LEVELS.indexOf(p.level)) : 1;
  };
  let initialised = false;
  onMount(() => {
    setPick(fresh());
    field?.focus();
  });
  createEffect(() => {
    if (initialised || state.projects.length === 0) return;
    initialised = true;
    setPick("proj", scopedIndex());
    setPick("level", levelOf(projNow()));
  });

  const projLabel = (id: string) => (id === WS ? t("cmp.workspace") : projectName(id));
  const projectText = () => {
    if (selectedProject()) return projLabel(selectedProject());
    return guessed() ? `${projLabel(guessed())} · ${t("cmp.deduced_tag")}` : t("cmp.deduced");
  };
  const projectIcon = (): IconName => projects()[pick.proj]?.opt.icon ?? "folder";
  const valueOf = (def: PillDef) => def.options[pick[def.id as keyof typeof pick]]?.label ?? "";

  const grow = () => {
    if (!field) return;
    field.style.height = "auto";
    field.style.height = `${Math.min(field.scrollHeight, 240)}px`;
  };

  const place = (anchor: HTMLElement) => {
    const fr = form?.getBoundingClientRect();
    const ar = anchor.getBoundingClientRect();
    return Math.max(0, Math.min(ar.left - (fr?.left ?? 0), (fr?.width ?? 400) - 300));
  };
  const openPop = (def: PillDef, anchor: HTMLElement) => {
    if (pop()?.for === def.id) return setPop(null);
    const items = def.options.map((o, i) => ({
      ...o,
      i,
      pid: def.id,
      active: i === pick[def.id as keyof typeof pick],
    }));
    setPopSel(
      Math.max(
        0,
        items.findIndex((x) => x.active),
      ),
    );
    setPop({ for: def.id, items, left: place(anchor) });
  };
  const openMore = (anchor: HTMLElement) => {
    if (pop()?.for === "more") return setPop(null);
    setPopSel(0);
    setPop({
      for: "more",
      left: place(anchor),
      items: [
        ...more().map((d, i) => ({
          label: d.title,
          note: valueOf(d),
          icon: d.icon,
          i,
          pid: "more",
          active: false,
        })),
        ...ACTIONS.map((a, i) => ({ ...a, i, pid: "act", active: false, grp: t("cmp.more.actions") })),
      ],
    });
  };
  const choose = (it: { pid: string; i: number; label: string; ins?: string }) => {
    if (it.pid === "ac") {
      setPop(null);
      const f = field;
      if (f && it.ins)
        void import("./assist").then((a) => {
          const next = a.insert(f, it.ins ?? "");
          if (!next) return;
          setText(next.text);
          queueMicrotask(() => {
            f.focus();
            f.setSelectionRange(next.pos, next.pos);
            grow();
          });
        });
      return;
    }
    if (it.pid === "more") {
      const def = more()[it.i];
      setPop(null);
      if (def && moreButton) openPop(def, moreButton);
      return;
    }
    if (it.pid === "act") {
      setPop(null);
      if (it.i === 0) fileInput?.click();
      else void toggleMic();
      return;
    }
    setPick(it.pid as keyof typeof pick, it.i);
    if (it.pid === "proj") {
      setPick("obj", 0);
      setPick("level", levelOf(projects()[it.i]?.id ?? ""));
    }
    if (it.pid === "host") setHost(it.i === 0 ? "" : (route()?.places[it.i - 1]?.host ?? ""));
    setPop(null);
    field?.focus();
  };

  const autocomplete = () => {
    const f = field;
    const mine = ++acSeq;
    if (!f) return;
    void Promise.all([loadStrings("composer"), import("./assist")]).then(async ([, a]) => {
      const found = await a.complete(f, projNow());
      if (mine !== acSeq) return;
      if (!found.length) return pop()?.for === "ac" ? setPop(null) : undefined;
      setPopSel(0);
      setPop({
        for: "ac",
        left: Math.max(0, Math.min(40, (form?.getBoundingClientRect().width ?? 400) - 280)),
        items: found.map((x, i) => ({ ...x, i, pid: "ac", active: false })),
      });
    });
  };

  const addFiles = (list: Iterable<File>) => {
    const picked = [...list];
    void Promise.all([loadStrings("composer"), import("./assist")]).then(([, a]) =>
      a.attach(picked, {
        add: (x) => setFiles((all) => [...all, x]),
        id: (key, id) => {
          const name = files().find((x) => x.key === key)?.name ?? "";
          setFiles((all) =>
            id ? all.map((x) => (x.key === key ? { ...x, id } : x)) : all.filter((x) => x.key !== key),
          );
          if (!id) toast(t("att.failed", { name }));
        },
      }),
    );
  };
  const clearFiles = () => {
    for (const f of files()) if (f.url) URL.revokeObjectURL(f.url);
    setFiles([]);
  };
  const toggleMic = async () => {
    if (stopDictation) return stopDictation();
    const [, a] = await Promise.all([loadStrings("composer"), import("./assist")]);
    const stop = a.listen({
      text: (said) => {
        setText((v) => (v ? `${v.trimEnd()} ` : "") + said);
        grow();
      },
      tick: setRec,
      end: (failed) => {
        stopDictation = undefined;
        setRec(null);
        if (failed) toast(t("rec.error"));
        field?.focus();
      },
    });
    if (!stop) return toast(t("rec.unsupported"));
    stopDictation = stop;
    setRec(0);
  };

  /** The project picked on the trust screen of the home folder, to start in instead. */
  let moved: string | undefined;
  const gate = (screen: TrustScreen) =>
    new Promise<boolean>((done) =>
      setTrust({
        screen,
        answer: (yes, project) => {
          setTrust(null);
          moved = project;
          done(yes);
        },
      }),
    );

  /** Without a project (or for all of them), the daemon asks which one, or files the work in Work when it is deep. */
  const go = async (value: string, p: string) => {
    const reply = await launch(
      ask,
      { cmd: "intent", text: value, project: p || null, autonomous: deep() },
      gate,
    );
    if (reply === "declined") return moved ? void go(value, moved) : undefined;
    setDeep(null);
    if (!reply) return toast(t("composer.error"));
    if (reply.reply === "filed") return toast(t("composer.filed"));
    if (reply.reply === "started") {
      toast(t("composer.started"));
      navigate(`/session?s=${reply.session}`);
    } else setAnswer({ text: value, reply, original: value });
  };
  const submit = (value: string) => {
    const v = value.trim();
    if (!v && files().length === 0) return field?.focus();
    setText("");
    if (field) field.style.height = "";
    const quick = /^\/t\s+(.+)$/s.exec(v);
    if (quick) {
      clearFiles();
      return void capture((quick[1] ?? "").trim());
    }
    const spoken = v
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .toLowerCase()
      .replace(/[\s?!.]+$/, "");
    if (/^(go|enchaine)$/.test(spoken) && projNow())
      return void send({ cmd: "pilot_next", project: projNow() });
    if (/^(on en est ou|ou en est-on)$/.test(spoken)) return navigate("/");
    const p = projNow();
    if (deep() || !p || p === WS) {
      clearFiles();
      return void go(v, p);
    }
    void start(v, p);
  };

  /** « /t <texte> »: a ticket in the source of the project in scope, no session. */
  const capture = async (title: string) => {
    const p = state.projects.find((x) => x.id === projNow()) ?? state.projects[0];
    if (!p) return toast(t("composer.error"));
    if (await send({ cmd: "create_ticket", project: p.id, title, objective: null }))
      toast(
        t(
          p.ticket_source === "github_issues"
            ? "composer.new_github"
            : p.ticket_source === "backlog_file"
              ? "composer.new_file"
              : "composer.new_tracker",
        ),
      );
    else toast(t("composer.error"));
  };

  /** A session of `p` with every choice of the menu; as in Claude Code, in the folder of the project. */
  const start = async (value: string, p: string) => {
    const option = (id: string) =>
      more().find((m) => m.id === id)?.options[pick[id as keyof typeof pick]]?.label;
    const goal = pick.obj > 0 ? option("obj") : undefined;
    const acc = state.accounts[pick.acc - 1];
    const attachments = files().flatMap((f) => (f.id ? [f.id] : []));
    clearFiles();
    const reply = await launch(
      ask,
      {
        cmd: "start_session",
        session: {
          text: value,
          project: p,
          objective: goal
            ? (state.objectives.find((o) => short(o.name) === goal && o.project === p)?.id ?? null)
            : null,
          autonomy: AUTONOMY[pick.level] ?? "balanced",
          account: pick.acc > 0 ? (acc?.id ?? null) : null,
          model: pick.model > 0 ? (option("model") ?? null) : null,
          effort: EFFORTS[pick.effort - 1] ?? null,
          budget_cents: null,
          new_worktree: pick.wt === WT_NEW,
          when: (["now", "night", "after_current"] as const)[pick.when] ?? "now",
          attachments,
          host: host() || undefined,
        },
      },
      gate,
    );
    if (reply === "declined") return moved ? void start(value, moved) : undefined;
    if (reply?.reply === "started") {
      toast(t("composer.started"));
      navigate(`/session?s=${reply.session}`);
    } else toast(t("composer.error"));
  };

  const onSlash = (e: KeyboardEvent) => {
    const el = e.target as HTMLElement;
    if (e.key === "/" && !["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) && !el.isContentEditable) {
      e.preventDefault();
      field?.focus();
    }
  };
  const onDown = (e: MouseEvent) => {
    if (!form?.contains(e.target as Node)) setPop(null);
  };
  onMount(() => {
    document.addEventListener("keydown", onSlash);
    document.addEventListener("mousedown", onDown);
  });
  onCleanup(() => {
    stopDictation?.();
    document.removeEventListener("keydown", onSlash);
    document.removeEventListener("mousedown", onDown);
  });

  return (
    <div class="cmp-wrap">
      <form
        class="cmp below"
        classList={{ drag: drag() }}
        ref={form}
        novalidate
        onSubmit={(e) => {
          e.preventDefault();
          submit(text());
        }}
        onFocusIn={() => void loadStrings("composer")}
        onDragOver={(e) => {
          e.preventDefault();
          setDrag(true);
        }}
        onDragLeave={(e) => {
          if (!form?.contains(e.relatedTarget as Node)) setDrag(false);
        }}
        onDrop={(e) => {
          e.preventDefault();
          setDrag(false);
          addFiles(e.dataTransfer?.files ?? []);
        }}
      >
        <Show when={files().length > 0}>
          <Suspense>
            <Tray.Files
              files={files()}
              onRemove={(f) => {
                if (f.url) URL.revokeObjectURL(f.url);
                setFiles((a) => a.filter((x) => x.key !== f.key));
              }}
            />
          </Suspense>
        </Show>
        <textarea
          ref={field}
          id={`cmp-${props.variant ?? "home"}`}
          name="prompt"
          rows="2"
          placeholder={t("cmp.placeholder")}
          aria-label={t("cmp.aria")}
          value={text()}
          onInput={(e) => {
            setText(e.currentTarget.value);
            grow();
            if (
              pop()?.for === "ac" ||
              /(^|\s)[@/][^\s]*$/.test(field?.value.slice(0, field.selectionStart) ?? "")
            )
              autocomplete();
          }}
          onPaste={(e) => {
            const pasted = e.clipboardData?.files;
            if (pasted?.length) {
              e.preventDefault();
              addFiles(pasted);
            }
          }}
          onKeyDown={(e) => {
            if (e.metaKey && e.key.toLowerCase() === "d") {
              e.preventDefault();
              setDeep((d) => !(d ?? false));
              return toast(t(deep() ? "composer.deep" : "composer.direct"));
            }
            if (pop()) {
              const n = pop()?.items.length ?? 1;
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                return setPopSel((i) => (i + (e.key === "ArrowDown" ? 1 : -1) + n) % n);
              }
              if (e.key === "Enter" || e.key === "Tab") {
                e.preventDefault();
                const it = pop()?.items[popSel()];
                return it && choose(it);
              }
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                return setPop(null);
              }
            }
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              form?.requestSubmit();
            }
          }}
        />
        <Show when={rec() !== null}>
          <Suspense>
            <Tray.Recording seconds={rec() ?? 0} />
          </Suspense>
        </Show>
        <div class="cmp-bar">
          <input
            name="attachments"
            type="file"
            multiple
            hidden
            ref={fileInput}
            onChange={(e) => {
              addFiles(e.currentTarget.files ?? []);
              e.currentTarget.value = "";
            }}
          />
          <button
            class="pill"
            type="button"
            data-pill="proj"
            title={t("cmp.pill.project")}
            onClick={(e) => openPop(projectPill(), e.currentTarget)}
          >
            <Show when={target()} fallback={<Icon name={projectIcon()} />}>
              {(p) => <span class={`pdot p${p().color}`} />}
            </Show>
            <span>{projectText()}</span>
            <Icon name="down" class="chev" />
          </button>
          <button
            ref={moreButton}
            class="pill pill-more"
            type="button"
            title={t("cmp.more.title")}
            aria-label={t("cmp.more.title")}
            onClick={(e) => openMore(e.currentTarget)}
          >
            <Icon name="more" />
          </button>
          <span class="sp" />
          <Show when={rec() !== null}>
            <button class="ib on" type="button" title={t("cmp.mic")} onClick={toggleMic}>
              <Icon name="mic" />
            </button>
          </Show>
          <span class="cmp-hint">{t("cmp.enter")}</span>
          <button class="btn primary icon send" type="submit" title={t("cmp.send")}>
            <Icon name="up" />
          </button>
        </div>
        <Show when={drag()}>
          <Suspense>
            <Tray.Drop />
          </Suspense>
        </Show>
        <div class="cmp-pop" role="listbox" hidden={!pop()} style={{ left: `${pop()?.left ?? 0}px` }}>
          <Show when={pop()}>
            {(p) => (
              <For each={p().items}>
                {(it, i) => (
                  <>
                    <Show when={it.grp && p().items[i() - 1]?.grp !== it.grp}>
                      <div class="grp">{it.grp}</div>
                    </Show>
                    <div
                      class="opt"
                      role="option"
                      aria-selected={popSel() === i()}
                      onMouseDown={(e) => {
                        e.preventDefault();
                        choose(it);
                      }}
                    >
                      <Show when={it.icon}>{(ic) => <Icon name={ic()} />}</Show>
                      <Show when={it.logo}>
                        <ProviderLogo provider={it.logo ?? ""} />
                      </Show>
                      <span class="l">{it.label}</span>
                      <Show when={it.note}>
                        <small>{it.note}</small>
                      </Show>
                      <Show when={it.active}>
                        <Icon name="check" class="ck" />
                      </Show>
                    </div>
                  </>
                )}
              </For>
            )}
          </Show>
        </div>
      </form>
      <Show when={trust()}>
        {(q) => (
          <Suspense>
            <Trust screen={q().screen} onAnswer={q().answer} />
          </Suspense>
        )}
      </Show>
      <div class="answer" hidden={!answer()}>
        <Show when={answer()}>
          {(a) => (
            <>
              <div class="top">
                <Icon name="bot" />
                <span>{a().original}</span>
                <button
                  class="btn ghost icon sm x"
                  type="button"
                  title={t("composer.close")}
                  onClick={() => setAnswer(null)}
                >
                  <Icon name="x" />
                </button>
              </div>
              <Show
                when={
                  a().reply.reply === "answer" ? (a().reply as Extract<Reply, { reply: "answer" }>) : null
                }
                fallback={
                  <>
                    <p>{t("cmp.which_project")}</p>
                    <div class="acts">
                      <For each={state.projects}>
                        {(p) => (
                          <button
                            class="btn sm"
                            type="button"
                            onClick={() => {
                              setAnswer(null);
                              void start(a().original, p.id);
                            }}
                          >
                            <span class={`pdot p${p.color}`} />
                            {projectName(p.id)}
                          </button>
                        )}
                      </For>
                      <button
                        class="btn sm"
                        type="button"
                        onClick={() => {
                          setAnswer(null);
                          void go(a().original, WS);
                        }}
                      >
                        <Icon name="layers" />
                        {t("cmp.workspace")}
                      </button>
                    </div>
                  </>
                }
              >
                {(r) => (
                  <>
                    <p>{r().text}</p>
                    <div class="acts">
                      <For each={r().actions}>
                        {(act) => (
                          <button
                            class="btn sm"
                            classList={{ primary: act.primary }}
                            type="button"
                            onClick={() => setAnswer(null)}
                          >
                            {act.label}
                          </button>
                        )}
                      </For>
                    </div>
                  </>
                )}
              </Show>
            </>
          )}
        </Show>
      </div>
    </div>
  );
}

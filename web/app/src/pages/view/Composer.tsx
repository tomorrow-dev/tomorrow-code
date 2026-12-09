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
import { isProject } from "../../format";
import type { Autonomy } from "../../gen/Autonomy";
import type { Reply } from "../../gen/Reply";
import type { TrustScreen } from "../../gen/TrustScreen";
import type { Key } from "../../i18n";
import { loadStrings, t } from "../../i18n";
import { navigate, project } from "../../router";
import { Icon, ProviderLogo } from "../../shell/Icon";
import type { IconName } from "../../shell/icons";
import { toast } from "../../ui";
import { launch } from "./launch";
import type { Attached } from "./tray";

const Tray = {
  Files: lazy(() => import("./tray").then((m) => ({ default: m.Files }))),
  Recording: lazy(() => import("./tray").then((m) => ({ default: m.Recording }))),
  Drop: lazy(() => import("./tray").then((m) => ({ default: m.Drop }))),
};

const Trust = lazy(() => loadStrings("session").then(() => import("../session/Trust")));

const WS = "workspace";
const LEVEL_INDEX: Record<Autonomy, number> = { cautious: 0, balanced: 1, autonomous: 2 };
const LEVELS: { label: Key; note: Key }[] = [
  { label: "cmp.level.cautious", note: "cmp.level.cautious_note" },
  { label: "cmp.level.balanced", note: "cmp.level.balanced_note" },
  { label: "cmp.level.autonomous", note: "cmp.level.autonomous_note" },
];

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
const QUESTION =
  /^(o[uù] en est|pause|reprends?|bascule|qu.est-ce|combien|co[uû]t|montre|lance #\d+|where|what|how many|pause|resume)/i;
const WORKSPACE = /tous les projets|workspace|partout|chaque projet|all projects|everywhere/i;

type Answer = { text: string; reply: Reply; original: string } | null;

const fresh = () => ({ proj: 0, obj: 0, level: 1, acc: 0, model: 0, effort: 0, budget: 0, wt: 0, when: 0 });
/** Choices of the input, shared with the "New session" page which reads them for its summary line. */
export const [pick, setPick] = createStore(fresh());
/** The host the new session starts on; "" until the route of its project is known. */
export const [host, setHost] = createSignal("");

export function Composer(props: { variant?: "home" | "new"; seed?: () => string }) {
  const isNew = () => props.variant === "new";
  const [text, setText] = createSignal(props.seed?.() ?? "");
  const [open, setOpen] = createSignal(false);
  /** Depth picked with Meta+D; `null` lets the core choose from the text. */
  const [deep, setDeep] = createSignal<boolean | null>(null);
  const [pop, setPop] = createSignal<{
    for: string;
    items: (Option & { i: number; active: boolean; grp?: string; pid: string; ins?: string })[];
    left: number;
  } | null>(null);
  const [popSel, setPopSel] = createSignal(0);
  const [answer, setAnswer] = createSignal<Answer>(null);
  const [trust, setTrust] = createSignal<{ screen: TrustScreen; answer: (yes: boolean) => void } | null>(
    null,
  );
  const [files, setFiles] = createSignal<Attached[]>([]);
  const [drag, setDrag] = createSignal(false);
  const [rec, setRec] = createSignal<number | null>(null);
  let stopDictation: (() => void) | undefined;
  let acSeq = 0;
  let form: HTMLFormElement | undefined;
  let field: HTMLTextAreaElement | undefined;
  let fileInput: HTMLInputElement | undefined;

  const projects = createMemo<{ id: string; opt: Option }[]>(() =>
    isNew()
      ? state.projects.map((p) => ({ id: p.id, opt: { label: p.id, note: p.path } }))
      : [
          { id: "", opt: { label: t("cmp.deduced"), note: t("cmp.deduced_note"), icon: "wand" } },
          ...state.projects.map((p) => ({ id: p.id, opt: { label: p.id, note: p.path } })),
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

  const objectives = createMemo<Option[]>(() => [
    { label: t("cmp.obj_none"), note: t("cmp.obj_none_note") },
    ...state.objectives
      .filter((o) => o.project === (selectedProject() || project()) && o.done < o.total)
      .map((o) => ({ label: short(o.name), note: `${o.done}/${o.total}` })),
  ]);
  const accounts = createMemo<Option[]>(() => [
    { label: t("cmp.acc_auto"), note: "Router" },
    ...state.accounts.map((a) => ({ label: a.name, note: a.plan, logo: a.provider })),
  ]);
  const choices = createMemo<PillDef[]>(() => [
    { id: "proj", icon: "folder", title: t("cmp.pill.project"), options: projects().map((p) => p.opt) },
    { id: "obj", icon: "target", title: t("cmp.pill.goal"), options: objectives() },
    {
      id: "level",
      icon: "shield",
      title: t("cmp.pill.autonomy"),
      options: LEVELS.map((l) => ({ label: t(l.label), note: t(l.note) })),
    },
    { id: "acc", icon: "user", title: t("cmp.pill.account"), options: accounts() },
  ]);
  /** On the home page only the project stays in view; the other choices go under « … ». */
  const pills = () => (isNew() ? choices() : choices().slice(0, 1));
  const more = createMemo<PillDef[]>(() => [
    ...(isNew() ? [] : choices().slice(1)),
    {
      id: "model",
      icon: "more",
      title: t("cmp.more.model"),
      options: [
        { label: t("cmp.more.router") },
        { label: "opus-5.5" },
        { label: "sonnet-5.5" },
        { label: "gpt-5.3-codex" },
      ],
    },
    ...(isNew()
      ? [
          {
            id: "effort",
            icon: "more" as const,
            title: t("cmp.more.effort"),
            options: [t("cmp.more.adaptive"), "low", "medium", "high", "max"].map((label) => ({ label })),
          },
          {
            id: "budget",
            icon: "more" as const,
            title: t("cmp.more.budget"),
            options: [t("cmp.more.budget_rule"), "5 $", "20 $", t("cmp.more.no_limit")].map((label) => ({
              label,
            })),
          },
          {
            id: "wt",
            icon: "more" as const,
            title: t("cmp.more.worktree"),
            options: [t("cmp.more.wt_new"), t("cmp.more.wt_current")].map((label) => ({ label })),
          },
        ]
      : []),
    {
      id: "when",
      icon: "more",
      title: t("cmp.more.when"),
      options: [
        { label: t("cmp.more.now") },
        { label: t("cmp.more.night") },
        ...(isNew() ? [{ label: t("cmp.more.after") }] : []),
      ],
    },
    ...(isNew()
      ? []
      : [
          {
            id: "act",
            icon: "more" as const,
            title: t("cmp.more.actions"),
            options: [
              { label: t("cmp.attach"), icon: "clip" as const },
              { label: t("cmp.mic"), icon: "mic" as const },
            ],
          },
        ]),
  ]);

  // Start on the project in scope, with its autonomy level.
  let initialised = false;
  onMount(() => setPick(fresh()));
  createEffect(() => {
    if (initialised || state.projects.length === 0) return;
    initialised = true;
    setPick("proj", scopedIndex());
    const p =
      state.projects.find((x) => isProject(x.id, project())) ?? (isNew() ? state.projects[0] : undefined);
    if (p) setPick("level", LEVEL_INDEX[p.autonomy]);
  });

  const guessed = createMemo(() => {
    const value = text().trim().toLowerCase();
    if (!value) return "";
    if (WORKSPACE.test(value)) return WS;
    return state.projects.find((p) => value.includes(p.id.toLowerCase()))?.id ?? "";
  });
  const projNow = () => selectedProject() || guessed() || project();
  const projLabel = (id: string) => (id === WS ? t("cmp.workspace") : id);

  const pillLabel = (def: PillDef) => {
    if (def.id === "proj" && !selectedProject())
      return guessed() ? `${projLabel(guessed())} · ${t("cmp.deduced_tag")}` : t("cmp.deduced");
    return def.options[pick[def.id as keyof typeof pick]]?.label ?? "";
  };
  const pillIcon = (def: PillDef): IconName =>
    def.options[pick[def.id as keyof typeof pick]]?.icon ?? def.icon;

  const grow = () => {
    if (!field) return;
    field.style.height = "auto";
    field.style.height = `${Math.min(field.scrollHeight, 240)}px`;
  };

  const shut = () => {
    if (!text().trim() && files().length === 0 && !pop() && !form?.contains(document.activeElement))
      setOpen(false);
  };

  const openPop = (def: PillDef | PillDef[], id: string, anchor: HTMLElement) => {
    if (pop()?.for === id) return setPop(null);
    const defs = Array.isArray(def) ? def : [def];
    const items = defs.flatMap((d) =>
      d.options.map((o, i) => ({
        ...o,
        i,
        pid: d.id,
        grp: Array.isArray(def) ? d.title : undefined,
        active: i === pick[d.id as keyof typeof pick],
      })),
    );
    const fr = form?.getBoundingClientRect();
    const ar = anchor.getBoundingClientRect();
    setPopSel(
      Math.max(
        0,
        items.findIndex((x) => x.active),
      ),
    );
    setPop({
      for: id,
      items,
      left: Math.max(0, Math.min(ar.left - (fr?.left ?? 0), (fr?.width ?? 400) - 280)),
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
    if (it.pid === "act") {
      setPop(null);
      if (it.i === 0) fileInput?.click();
      else void toggleMic();
      return;
    }
    setPick(it.pid as keyof typeof pick, it.i);
    if (it.pid === "proj") {
      setPick("obj", 0);
      const p = state.projects.find((x) => x.id === projects()[it.i]?.id);
      if (p) setPick("level", LEVEL_INDEX[p.autonomy]);
    }
    if (it.pid === "model" || it.pid === "when")
      toast(`${more().find((m) => m.id === it.pid)?.title} : ${it.label}`, { ms: 1800 });
    setPop(null);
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

  const gate = (screen: TrustScreen) =>
    new Promise<boolean>((done) =>
      setTrust({
        screen,
        answer: (yes) => {
          setTrust(null);
          done(yes);
        },
      }),
    );

  const go = async (value: string, p: string) => {
    const reply = await launch(
      ask,
      { cmd: "intent", text: value, project: p || null, autonomous: deep() },
      gate,
    );
    if (reply === "declined") return;
    setDeep(null);
    if (!reply) return toast(t("composer.error"));
    if (reply.reply === "framing") return toast(t("composer.framing"));
    if (reply.reply === "started") {
      toast(t("composer.started"));
      navigate(`/session?s=${reply.session}`);
    } else setAnswer({ text: value, reply, original: value });
  };
  const submit = (value: string) => {
    const v = value.trim();
    if (!v && files().length === 0) return field?.focus();
    setText("");
    clearFiles();
    if (field) field.style.height = "";
    const quick = /^\/t\s+(.+)$/s.exec(v);
    if (quick) return void capture((quick[1] ?? "").trim());
    const spoken = v
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .toLowerCase()
      .replace(/[\s?!.]+$/, "");
    if (/^(go|enchaine)$/.test(spoken) && projNow())
      return void send({ cmd: "pilot_next", project: projNow() });
    if (/^(on en est ou|ou en est-on)$/.test(spoken)) return navigate("/");
    if (isNew()) return void start(v);
    void go(v, QUESTION.test(v) ? "" : projNow());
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

  /** "New session": every option of the input goes with the text. */
  const start = async (value: string) => {
    const goal = objectives()[pick.obj];
    const acc = state.accounts[pick.acc - 1];
    const model = more().find((m) => m.id === "model")?.options[pick.model]?.label;
    const reply = await launch(
      ask,
      {
        cmd: "start_session",
        session: {
          text: value,
          project: projNow(),
          objective:
            pick.obj > 0
              ? (state.objectives.find((o) => short(o.name) === goal?.label && o.project === projNow())?.id ??
                null)
              : null,
          autonomy: (["cautious", "balanced", "autonomous"] as const)[pick.level] ?? "balanced",
          account: pick.acc > 0 ? (acc?.id ?? null) : null,
          model: pick.model > 0 ? (model ?? null) : null,
          effort:
            pick.effort > 0
              ? (more().find((m) => m.id === "effort")?.options[pick.effort]?.label ?? null)
              : null,
          budget_cents: ([null, 500, 2000, 0] as const)[pick.budget] ?? null,
          new_worktree: pick.wt === 0,
          when: (["now", "night", "after_current"] as const)[pick.when] ?? "now",
          attachments: files().flatMap((f) => (f.id ? [f.id] : [])),
          host: host() || undefined,
        },
      },
      gate,
    );
    if (reply === "declined") return;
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
    if (!form?.contains(e.target as Node)) {
      setPop(null);
      setTimeout(shut, 0);
    }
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
    <div class={isNew() ? "" : "intent"}>
      <div>
        <form
          class={`cmp ${isNew() ? "" : "compact "}below`}
          classList={{ open: open() }}
          ref={form}
          novalidate
          onSubmit={(e) => {
            e.preventDefault();
            submit(text());
          }}
          onFocusIn={() => {
            setOpen(true);
            void loadStrings("composer");
          }}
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
          onFocusOut={() => setTimeout(shut, 150)}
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
          <Show when={!isNew()}>
            <svg class="i cmp-lead" viewBox="0 0 24 24" aria-hidden="true">
              <path d="m9 18 6-6-6-6" />
            </svg>
          </Show>
          <textarea
            ref={field}
            rows={isNew() ? "3" : "1"}
            placeholder={isNew() ? t("new.placeholder") : t("cmp.placeholder")}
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
            <Show when={isNew()}>
              <button class="ib" type="button" title={t("cmp.attach")} onClick={() => fileInput?.click()}>
                <Icon name="clip" />
              </button>
            </Show>
            <input
              type="file"
              multiple
              hidden
              ref={fileInput}
              onChange={(e) => {
                addFiles(e.currentTarget.files ?? []);
                e.currentTarget.value = "";
              }}
            />
            <For each={pills()}>
              {(def) => (
                <button
                  class="pill"
                  type="button"
                  data-pill={def.id}
                  title={def.title}
                  onClick={(e) => openPop(def, def.id, e.currentTarget)}
                >
                  <Icon name={pillIcon(def)} />
                  <span>{pillLabel(def)}</span>
                  <Icon name="down" class="chev" />
                </button>
              )}
            </For>
            <button
              class="pill pill-more"
              type="button"
              title={t("cmp.more.title")}
              onClick={(e) => openPop(more(), "more", e.currentTarget)}
            >
              <Icon name="more" />
            </button>
            <span class="sp" />
            <Show when={isNew() || rec() !== null}>
              <button
                class={`ib ${rec() === null ? "" : "on"}`}
                type="button"
                title={t("cmp.mic")}
                onClick={toggleMic}
              >
                <Icon name="mic" />
              </button>
            </Show>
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
      </div>
      <Show when={!isNew()}>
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
                                void go(a().original, p.id);
                              }}
                            >
                              <span class={`pdot p${p.color}`} />
                              {p.id}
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
      </Show>
    </div>
  );
}

import { createEffect, createMemo, createSignal, For, on, onCleanup, Show } from "solid-js";
import { act } from "../activity/store";
import { refusalAll, state } from "../data";
import { queue } from "../decisions";
import { plainDate, planName, projectName, when } from "../format";
import type { History } from "../gen/History";
import type { JournalHit } from "../gen/JournalHit";
import { type Key, locale, say, t } from "../i18n";
import { effortName, modelPick, PRESETS } from "../models";
import { ALL_PAGES } from "../nav";
import { http } from "../net";
import { askWork, type KeyAction, setTellAsked } from "../pages/backlog/keys";
import { navigate, param, path, project } from "../router";
import { applyTheme, THEMES } from "../theme";
import {
  paletteOpen,
  sessionCommands,
  setComposerInsert,
  setNewProjectOpen,
  setPaletteOpen,
  toast,
} from "../ui";
import { lastActs } from "../ui/ActionMenu";
import { Mark } from "../ui/Mark";

/** The bar "Dis-moi" lives on the work page: it opens first. */
const withTell = (run: () => void) => () => {
  if (path() !== "/work") {
    navigate("/work");
    setTimeout(run, 400);
  } else run();
};

const WORK_KEYS: [KeyAction, Key, string][] = [
  ["todo", "palette.work_todo", "1"],
  ["doing", "palette.work_doing", "2"],
  ["done", "palette.work_done", "3"],
  ["accept", "palette.work_accept", "A"],
  ["later", "palette.work_later", "L"],
  ["reject", "palette.work_reject", "R"],
  ["merge", "palette.work_merge", "M"],
];

interface Entry {
  group: string;
  label: string;
  hint: string;
  run: () => void;
  /** Rare commands only show once something is typed. */
  rare?: boolean;
  /** The extract of a conversation that holds what was typed. */
  snippet?: string;
}

/** The conversations the palette shows at most. */
const HITS = 5;

export default function Palette() {
  const [query, setQuery] = createSignal("");
  const [index, setIndex] = createSignal(0);
  const close = () => {
    setTarget(null);
    setPaletteOpen(false);
  };
  const [target, setTarget] = createSignal<{ id: string; title: string } | null>(null);
  let input: HTMLInputElement | undefined;
  // Past two characters, the journal looks for the words in the prompts and replies too.
  const [hits, setHits] = createSignal<JournalHit[]>([]);
  createEffect(
    on(query, (q) => {
      const term = q.trim();
      setHits([]);
      if (term.length <= 2 || target()) return;
      let live = true;
      const timer = setTimeout(async () => {
        const res = await http(`/api/history?${new URLSearchParams({ q: term })}`, undefined, {
          background: true,
        }).catch(() => null);
        if (!live || !res?.ok) return;
        const found: History = await res.json();
        if (live) setHits(found.hits.slice(0, HITS));
      }, 250);
      onCleanup(() => {
        live = false;
        clearTimeout(timer);
      });
    }),
  );

  const entries = createMemo<Entry[]>(() => [
    ...lastActs().map((a) => ({
      group: t("palette.object"),
      label: a.label,
      hint: a.keys ?? "",
      run: a.run,
    })),
    ...(queue().length > 0
      ? [
          {
            group: t("palette.suggested"),
            label: t("palette.answer_n", { n: queue().length }),
            hint: "",
            run: () => navigate("/"),
          },
        ]
      : []),
    {
      group: t("palette.suggested"),
      label: t("palette.start"),
      hint: "",
      run: () => setNewProjectOpen(true),
    },
    ...ALL_PAGES.filter((p) => p.id !== "new" && (p.id !== "code" || project())).map((p) => ({
      group: t("palette.go"),
      label: t(p.label),
      hint: p.key ? `g ${p.key}` : "",
      run: () => navigate(p.path),
    })),
    ...state.projects.map((p) => ({
      group: t("palette.projects"),
      label: projectName(p.id),
      hint: state.hosts.length > 1 ? (state.hosts.find((h) => h.id === p.host)?.name ?? "") : "",
      run: () => navigate("/", { project: p.id }),
    })),
    {
      group: t("keys.work"),
      rare: true,
      label: t("palette.work_create"),
      hint: "C",
      run: () => {
        if (path() !== "/work") navigate("/work");
        askWork("create");
      },
    },
    ...(["list", "board", "timeline", "graph"] as const).map((v) => ({
      group: t("keys.work"),
      rare: true,
      label: t(`wk.${v}` as Key),
      hint: "V",
      run: () => navigate(`/work?v=${v}`),
    })),
    ...(["milestones", "triage"] as const).map((v) => ({
      group: t("keys.work"),
      label: t(v === "milestones" ? "wl.milestones" : "wt.title"),
      hint: "",
      run: () => navigate(`/work?v=${v}`),
    })),
    ...(path() === "/work"
      ? [
          {
            group: t("keys.work"),
            rare: true,
            label: t("palette.work_filter"),
            hint: "/",
            run: () => askWork("filter"),
          },
          ...WORK_KEYS.map(([action, label, hint]) => ({
            group: t("keys.work"),
            rare: true,
            label: t(label),
            hint,
            run: () => askWork(action),
          })),
        ]
      : []),
    { group: t("palette.actions"), label: t("nav.new_session"), hint: "C", run: () => navigate("/new") },
    {
      group: t("palette.go"),
      rare: true,
      label: t("set.s.compat"),
      hint: "",
      run: () => navigate("/settings/compat"),
    },
    {
      group: t("palette.actions"),
      rare: true,
      label: t("palette.pair"),
      hint: t("palette.pair_hint"),
      run: () => navigate("/settings/system"),
    },
    ...THEMES.map((th) => ({
      group: t("palette.actions"),
      label: t("palette.theme", { name: t(`theme.${th}` as const) }),
      hint: "",
      run: () => applyTheme(th),
    })),
    {
      group: t("palette.actions"),
      rare: true,
      label: t("palette.language", { name: locale() === "fr" ? "English" : "Français" }),
      hint: "",
      run: () =>
        void import("../pages/settings/Settings").then((m) =>
          m.pickLanguage(locale() === "fr" ? "en" : "fr"),
        ),
    },
    ...state.sessions.map((s) => ({
      group: t("palette.sessions"),
      rare: true,
      label: s.title,
      hint: say(s.status),
      run: () => navigate(`/session?s=${s.id}`),
    })),
    ...state.sessions
      .filter((s) => s.state === "working" || s.state === "waiting" || s.state === "queued")
      .map((s) => ({
        group: t("palette.peers"),
        rare: true,
        label: t("palette.message_to", { name: s.title }),
        hint: s.status,
        run: () => {
          setTarget({ id: s.id, title: s.title });
          setPaletteOpen(true);
        },
      })),
    ...state.decisions.map((dec) => ({
      group: t("palette.waiting"),
      rare: true,
      label: say(dec.title),
      hint: dec.impact_label,
      run: () => navigate("/"),
    })),
    ...state.sessions
      .filter((s) => s.state === "waiting")
      .map((s) => ({
        group: t("palette.waiting"),
        rare: true,
        label: s.title,
        hint: s.status,
        run: () => navigate(`/session?s=${s.id}`),
      })),
    ...sessionCommands().map((c) => ({
      group: t("palette.commands"),
      rare: true,
      label: `/${c.name}`,
      hint: c.summary,
      run: () => setComposerInsert(`/${c.name} `),
    })),
    ...(path() === "/session" && param("s")
      ? PRESETS.map((p) => {
          const label = p.effort ? `${p.label} · ${effortName(p.effort)}` : p.label;
          return {
            group: t("palette.models"),
            rare: true,
            label,
            hint: "",
            run: () => {
              void act({
                label: t("session.t.model", { model: label }),
                run: () => refusalAll(modelPick(param("s") ?? "", "", p.model, p.effort)),
              });
            },
          };
        })
      : []),
    ...state.accounts.map((a) => ({
      group: t("palette.accounts"),
      rare: true,
      label: t("palette.switch_to", { name: a.name }),
      hint: `${a.provider} · ${planName(a.plan)}`,
      run: () => toast(t("palette.switched", { name: a.name })),
    })),
  ]);
  const results = createMemo(() => {
    if (target()) return [];
    const q = query().trim().toLowerCase();
    if (!q) return entries().filter((e) => !e.rare);
    const found = entries().filter((e) => `${e.label} ${e.hint} ${e.group}`.toLowerCase().includes(q));
    // What nothing here recognizes, or anything typed: « Or ask me » sends the sentence to the bar "Dis-moi".
    const said = query().trim();
    return [
      ...found,
      ...hits().map((h) => ({
        group: t("palette.conversations"),
        label: h.title || state.sessions.find((s) => s.id === h.session)?.title || plainDate(h.at),
        hint: `${t("hit.turn", { n: h.turn })} · ${when(h.at)}`,
        snippet: h.text,
        run: () => navigate(`/session?s=${h.session}`),
      })),
      {
        group: t("palette.ask"),
        label: t("palette.work_ask", { text: said }),
        hint: "",
        run: withTell(() => setTellAsked(said)),
      },
    ];
  });
  createEffect(() => {
    if (paletteOpen()) {
      if (!target()) setQuery("");
      setIndex(0);
      queueMicrotask(() => input?.focus());
    }
  });
  createEffect(() => {
    results();
    setIndex(0);
  });

  const choose = (e: Entry) => {
    setPaletteOpen(false);
    e.run();
  };
  const onKey = (ev: KeyboardEvent) => {
    const peer = target();
    if (peer) {
      if (ev.key === "Enter" && query().trim()) {
        const text = query().trim();
        void act({
          label: t("palette.sent", { name: peer.title }),
          run: () => refusalAll([{ cmd: "session", session: peer.id, command: { type: "prompt", text } }]),
        });
        close();
      }
      return;
    }
    const n = results().length;
    if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
      ev.preventDefault();
      setIndex((i) => (i + (ev.key === "ArrowDown" ? 1 : -1) + n) % Math.max(n, 1));
    } else if (ev.key === "Enter") {
      const e = results()[index()];
      if (e) choose(e);
    }
  };

  return (
    <div
      class="scrim"
      id="palette"
      hidden={!paletteOpen()}
      onClick={(e) => e.target === e.currentTarget && close()}
    >
      <div class="palette" role="dialog" aria-label={t("palette.aria")}>
        <input
          name="command"
          ref={input}
          type="text"
          placeholder={
            target() ? t("palette.message_placeholder", { name: target()!.title }) : t("palette.placeholder")
          }
          aria-label={t("nav.search")}
          value={query()}
          onInput={(e) => setQuery(e.currentTarget.value)}
          onKeyDown={onKey}
        />
        <ul role="listbox">
          <Show when={paletteOpen()}>
            <For each={results()} fallback={<li class="empty">{target() ? "" : t("palette.empty")}</li>}>
              {(e, i) => (
                <>
                  <Show when={i() === 0 || results()[i() - 1]?.group !== e.group}>
                    <li class="grp">{e.group}</li>
                  </Show>
                  <li
                    class="opt"
                    classList={{ hit: !!e.snippet }}
                    role="option"
                    aria-selected={index() === i()}
                    onMouseMove={() => setIndex(i())}
                    onClick={() => choose(e)}
                  >
                    {e.label}
                    <small>{e.hint}</small>
                    <Show when={e.snippet}>
                      {(snip) => (
                        <span class="snip">
                          <Mark text={snip()} needle={query()} />
                        </span>
                      )}
                    </Show>
                  </li>
                </>
              )}
            </For>
          </Show>
        </ul>
        <div class="foot">
          <span>
            <kbd>↑</kbd> <kbd>↓</kbd> {t("palette.nav")}
          </span>
          <span>
            <kbd>↵</kbd> {t("palette.open")}
          </span>
          <span>
            <kbd>{t("palette.esc")}</kbd> {t("palette.close")}
          </span>
        </div>
      </div>
    </div>
  );
}

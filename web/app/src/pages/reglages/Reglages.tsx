import { createSignal, For, type JSX, Match, Switch as Pick, Show } from "solid-js";
import { act } from "../../activity/store";
import { refusalQuiet, state } from "../../data";
import { projectName } from "../../format";
import type { AutonomyChoice } from "../../gen/AutonomyChoice";
import { type Locale, locale, setLocale, t } from "../../i18n";
import { href, navigate, param, path } from "../../router";
import { Icon } from "../../shell/Icon";
import { applyTheme, theme } from "../../theme";
import { setPaletteOpen } from "../../ui";
import { AutonomyPicker, LEVELS } from "../../ui/Autonomy";
import { ErrorCard } from "../../ui/ErrorCard";
import { PageHeader } from "../../ui/PageHeader";
import { Select } from "../../ui/Select";
import { Skeleton } from "../../ui/Skeleton";
import { NoSource } from "../shared/NoSource";
import { PushRow, SystemSection } from "../systeme/Systeme";
import {
  createSettings,
  Field,
  fold,
  More,
  Query,
  Rest,
  SetRow,
  SettingsCtx,
  StatusLine,
  useSettings,
} from "./Fields";
import { PermissionsSection } from "./Permissions";
import { ProjectsSection } from "./Projets";

export const SECTIONS = [
  "general",
  "appearance",
  "agents",
  "accounts",
  "projects",
  "permissions",
  "notifications",
  "system",
  "advanced",
] as const;
type Section = (typeof SECTIONS)[number];

/** Where each setting of the daemon goes: shown at rest, or folded under « More settings ». The others are in
 * « Advanced »; the level of autonomy and the language have their own rows. */
const PLACE: Record<Section, { main: string[]; more: string[] }> = {
  general: { main: ["workspace", "cleanupPeriodDays", "autoUpdates"], more: ["autoUpdatesChannel"] },
  appearance: {
    main: ["prefersReducedMotion", "axScreenReader"],
    more: [
      "theme",
      "editorMode",
      "hideVimModeIndicator",
      "syntaxHighlightingDisabled",
      "scrollSpeed",
      "spinnerTipsEnabled",
      "teammateMode",
      "voiceEnabled",
      "discordPresence",
    ],
  },
  agents: {
    main: ["budget", "askTimeoutMinutes", "autopilot.default", "maxConcurrent"],
    more: [
      "outputStyle",
      "alwaysThinkingEnabled",
      "fastMode",
      "router.mode",
      "local_model",
      "executorModel",
      "strongModel",
      "subagents",
      "progress.interval",
      "completeAnswers",
      "showThinkingSummaries",
      "promptSuggestionEnabled",
      "autoDreamEnabled",
      "guardProfile",
    ],
  },
  accounts: { main: ["account"], more: [] },
  projects: { main: [], more: [] },
  permissions: { main: ["boundary"], more: ["default_permissions", "autoMode.accepted"] },
  notifications: {
    main: [
      "notifications.push.question",
      "notifications.push.permission",
      "notifications.push.failure",
      "notifications.push.batch",
      "channels.quietHours",
    ],
    more: ["notifications.push.progress"],
  },
  /** Folded with the rest of the system. */
  system: { main: [], more: ["workers", "memory_reserve_mb", "disk_alert_mb"] },
  advanced: { main: [], more: [] },
};
/** Rows of their own, never repeated in « Advanced ». */
const OWN = ["level", "autonomy", "lang"];
const PLACED = new Set([...OWN, ...Object.values(PLACE).flatMap((p) => [...p.main, ...p.more])]);

const THEME_CHOICES = ["system", "dark", "light"] as const;
const LANGS: Locale[] = ["fr", "en"];

/** The section in the address: `/settings/<id>`, `?adv=1` of the old links for « Advanced ». */
const sectionOf = (): Section => {
  const id = path().split("/")[2];
  if (SECTIONS.includes(id as Section)) return id as Section;
  return param("adv") ? "advanced" : "general";
};

const Fields = (props: { keys: string[] }) => <For each={props.keys}>{(k) => <Field k={k} />}</For>;

/** The rows of a section placed by `PLACE`, the rare ones folded. */
function Placed(props: { section: Section; children?: JSX.Element; after?: JSX.Element }) {
  return (
    <>
      {props.children}
      <Fields keys={PLACE[props.section].main} />
      {props.after}
      <Show when={PLACE[props.section].more.length > 0}>
        <More>
          <Fields keys={PLACE[props.section].more} />
        </More>
      </Show>
    </>
  );
}

/** The language, once: this screen at once, and what I write everywhere else from the next start. */
function pickLanguage(next: Locale): void {
  const was = locale();
  void act({
    label: t("settings.saved", { title: t("set.lang") }),
    target: "lang",
    key: "setting:global:lang",
    apply: () => {
      void setLocale(next, true);
      return () => void setLocale(was, true);
    },
    run: () =>
      refusalQuiet({ cmd: "set_setting", scope: "global", key: "lang", value: { t: "text", v: next } }),
  });
}

function Appearance() {
  return (
    <Placed section="appearance">
      <SetRow
        title={t("set.lang")}
        hint={t("set.lang_h")}
        words="language langue"
        status={<StatusLine key="lang" />}
      >
        <div class="seg av-seg" role="radiogroup" aria-label={t("set.lang")}>
          <For each={LANGS}>
            {(l) => (
              <button
                type="button"
                role="radio"
                aria-checked={locale() === l}
                onClick={() => locale() !== l && pickLanguage(l)}
              >
                {t(`opt.${l}`)}
              </button>
            )}
          </For>
        </div>
      </SetRow>
      <SetRow title={t("set.theme")} hint={t("set.theme_h")} words="theme dark light sombre clair">
        <div class="seg av-seg" role="radiogroup" aria-label={t("set.theme")}>
          <For each={THEME_CHOICES}>
            {(c) => (
              <button type="button" role="radio" aria-checked={theme() === c} onClick={() => applyTheme(c)}>
                {t(`set.theme.${c}`)}
              </button>
            )}
          </For>
        </div>
      </SetRow>
    </Placed>
  );
}

/** The words of the user's default level, read in the words of a project's. */
const GLOBAL_LEVEL: Record<string, AutonomyChoice> = {
  cautious: "validate_all",
  balanced: "validate_deliveries",
  autonomous: "autopilot",
};

function Agents() {
  const st = useSettings();
  const globalLevel = (): AutonomyChoice => {
    const v = st.find("autonomy")?.value;
    return (v?.t === "text" && GLOBAL_LEVEL[v.v]) || "validate_deliveries";
  };
  const pickGlobal = (l: AutonomyChoice) => {
    const s = st.find("autonomy");
    const v = Object.keys(GLOBAL_LEVEL).find((k) => GLOBAL_LEVEL[k] === l);
    if (s && v) void st.commit(s, { t: "text", v });
  };
  const project = () => (st.scope() === "global" ? null : st.scope());
  const missing = () => {
    const id = st.doc()?.needs_ticket_source;
    return id ? state.projects.find((p) => p.id === id) : undefined;
  };
  return (
    <Placed section="agents">
      <Show when={missing()}>
        {(p) => (
          <SetRow
            title={t("settings.pilot_needs")}
            hint={t("settings.pilot_needs_text", { project: projectName(p().id) })}
            wide
          >
            <NoSource project={p()} />
          </SetRow>
        )}
      </Show>
      <SetRow
        title={t("lvl.title")}
        hint={
          project() ? t("set.autonomy_one", { name: projectName(project() ?? "") }) : t("set.autonomy_all")
        }
        words={`autonomy autonomie ${LEVELS.map((l) => t(`lvl.${l}`)).join(" ")}`}
        status={<StatusLine key="autonomy" />}
        wide
      >
        <Show
          when={project()}
          fallback={<AutonomyPicker project="" note level={globalLevel()} pick={pickGlobal} />}
        >
          {(p) => <AutonomyPicker project={p()} note />}
        </Show>
      </SetRow>
    </Placed>
  );
}

function Link(props: { title: string; hint: string; to: string }) {
  return (
    <SetRow title={props.title} hint={props.hint}>
      <a class="btn sm" href={href(props.to)}>
        {t("set.open")}
      </a>
    </SetRow>
  );
}

function Advanced() {
  const st = useSettings();
  const [file, setFile] = createSignal(false);
  return (
    <>
      <Rest placed={PLACED} />
      <Show when={st.doc()?.toml}>
        {(toml) => (
          <SetRow title={t("settings.file")} hint={t("settings.file_hint")} wide={file()}>
            <button class="btn sm" type="button" aria-expanded={file()} onClick={() => setFile(!file())}>
              {file() ? t("set.hide") : t("set.show")}
            </button>
            <Show when={file()}>
              <pre class="code file set-file">{toml()}</pre>
            </Show>
          </SetRow>
        )}
      </Show>
    </>
  );
}

function Body(props: { id: Section }) {
  return (
    <Pick>
      <Match when={props.id === "general"}>
        <Placed section="general" />
      </Match>
      <Match when={props.id === "appearance"}>
        <Appearance />
      </Match>
      <Match when={props.id === "agents"}>
        <Agents />
      </Match>
      <Match when={props.id === "accounts"}>
        <Placed section="accounts">
          <Link title={t("set.usage")} hint={t("set.usage_h")} to="/capacity" />
          <Link title={t("set.journal")} hint={t("set.journal_h")} to="/journal" />
        </Placed>
      </Match>
      <Match when={props.id === "projects"}>
        <ProjectsSection />
      </Match>
      <Match when={props.id === "permissions"}>
        <PermissionsSection>
          <Placed section="permissions" />
        </PermissionsSection>
      </Match>
      <Match when={props.id === "notifications"}>
        <Placed section="notifications" after={<PushRow />} />
      </Match>
      <Match when={props.id === "system"}>
        <SystemSection>
          <Fields keys={PLACE.system.more} />
        </SystemSection>
      </Match>
      <Match when={props.id === "advanced"}>
        <Advanced />
      </Match>
    </Pick>
  );
}

/**
 * The settings, on one route: the sections on the left, one page of 720 px, one search at the top that runs through
 * every section. Every change is saved at once, on its row.
 */
export default function Reglages() {
  const [query, setQuery] = createSignal("");
  const [scope, setScope] = createSignal(param("scope") ?? param("s") ?? "global");
  const st = createSettings(scope);
  const q = () => fold(query().trim());
  const name = (s: Section) => t(`set.s.${s}`);
  const scopes = () =>
    (st.doc()?.scopes ?? []).map((s) => ({
      value: s.id,
      label: s.id === "global" ? t("settings.scope_all") : projectName(s.label.trim() || s.id),
    }));
  const pickScope = (v: string) => {
    setScope(v);
    navigate(`${path()}${v === "global" ? "" : `?scope=${encodeURIComponent(v)}`}`, { replace: true });
  };
  const go = (s: Section) => {
    setQuery("");
    navigate(`/settings/${s}${scope() === "global" ? "" : `?scope=${encodeURIComponent(scope())}`}`, {
      replace: true,
    });
  };
  return (
    <main class="pg-set">
      <PageHeader
        title={t("set.title")}
        action={
          <>
            <Show when={scopes().length > 1}>
              <Select label={t("settings.scope")} value={scope()} choices={scopes()} onPick={pickScope} />
            </Show>
            <label class="set-q">
              <Icon name="search" />
              <input
                type="search"
                name="q"
                placeholder={t("set.search")}
                aria-label={t("set.search")}
                value={query()}
                onInput={(e) => setQuery(e.currentTarget.value)}
              />
            </label>
          </>
        }
      />
      <div class="set-wrap">
        <nav class="set-nav" aria-label={t("settings.sections")}>
          <For each={SECTIONS}>
            {(s) => (
              <a
                href={href(`/settings/${s}`)}
                aria-current={!q() && sectionOf() === s ? "page" : undefined}
                onClick={(e) => {
                  e.preventDefault();
                  go(s);
                }}
              >
                {name(s)}
              </a>
            )}
          </For>
        </nav>
        <div class="set-page">
          <Show when={st.failed()}>
            <ErrorCard what={t("set.what")} retry={st.refetch} />
          </Show>
          <SettingsCtx.Provider value={st}>
            <Query.Provider value={q}>
              <Show
                when={st.doc() || st.failed()}
                fallback={
                  <div aria-busy="true">
                    <For each={["40%", "100%", "70%", "90%"]}>
                      {(w) => <Skeleton width={w} height="18px" />}
                    </For>
                  </div>
                }
              >
                <Show
                  when={q()}
                  fallback={
                    <section class="set-sec">
                      <h2>{name(sectionOf())}</h2>
                      <Body id={sectionOf()} />
                    </section>
                  }
                >
                  <div class="set-search">
                    <For each={SECTIONS}>
                      {(s) => (
                        <section class="set-sec">
                          <h2>{name(s)}</h2>
                          <Body id={s} />
                        </section>
                      )}
                    </For>
                    <div class="set-none ui-empty" role="status">
                      <p>{t("set.none", { q: query().trim() })}</p>
                      <button class="btn" type="button" onClick={() => setPaletteOpen(true)}>
                        {t("set.ask_me")}
                      </button>
                    </div>
                  </div>
                </Show>
              </Show>
            </Query.Provider>
          </SettingsCtx.Provider>
        </div>
      </div>
    </main>
  );
}

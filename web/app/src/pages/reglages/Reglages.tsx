import { createSignal, For, type JSX, lazy, Show } from "solid-js";
import { act } from "../../activity/store";
import { refusal, state } from "../../data";
import type { SettingsDoc } from "../../gen/SettingsDoc";
import type { SettingValue } from "../../gen/SettingValue";
import { type Locale, locale, setLocale, t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { href, param } from "../../router";
import { applyTheme, theme } from "../../theme";
import { setPaletteOpen } from "../../ui";
import { AutonomyPicker } from "../../ui/Autonomy";
import { ErrorCard } from "../../ui/ErrorCard";
import { Skeleton } from "../../ui/Skeleton";
import "./reglages.css";

/** The technical form, loaded only when « Advanced » is opened. */
const Avance = lazy(() => import("./Avance"));

const load = (): Promise<SettingsDoc> => getJson("/api/settings?scope=global");

const THEME_CHOICES = ["system", "dark", "light"] as const;
const GROUPS = ["autonomy", "look", "notif", "account", "privacy"] as const;
type Group = (typeof GROUPS)[number];
type Row = { group: Group; title: string; hint: string; node: () => JSX.Element };
const groupName = (g: Group) => t(`set.g.${g}`);

/** Settings in five groups with a search; everything technical is under « Advanced ». */
export default function Reglages() {
  const [doc, { refetch, mutate }] = createResource("global", load);
  const [query, setQuery] = createSignal("");
  const [open, setOpen] = createSignal(!!param("s") || !!param("adv"));
  const q = () => query().trim().toLowerCase();
  const item = (key: string) =>
    doc()
      ?.sections.flatMap((x) => x.items)
      .find((s) => s.key === key);
  const flag = (key: string) => {
    const v = item(key)?.value;
    return v?.t === "bool" && v.v;
  };
  const patch = (key: string, value: SettingValue) =>
    mutate((d) =>
      d
        ? {
            ...d,
            sections: d.sections.map((sec) => ({
              ...sec,
              items: sec.items.map((it) => (it.key === key ? { ...it, value } : it)),
            })),
          }
        : d,
    );
  /** The common action line: the new value is on screen at once and nothing is remounted; it comes back if refused. */
  const save = (key: string, value: SettingValue, label: string) => {
    const was = item(key)?.value;
    return act({
      label: t("settings.saved", { title: label }),
      target: key,
      key: `setting:${key}`,
      apply: () => {
        patch(key, value);
        return () => was && patch(key, was);
      },
      run: () => refusal({ cmd: "set_setting", scope: "global", key, value }),
      undo: async () => {
        if (was) await refusal({ cmd: "set_setting", scope: "global", key, value: was });
        void refetch();
      },
    }).then((ok) => {
      if (ok) void refetch();
      return ok;
    });
  };
  const switchOf = (key: string, label: string) => (
    <button
      class="sw-btn"
      type="button"
      role="switch"
      aria-checked={flag(key)}
      aria-label={label}
      onClick={() => void save(key, { t: "bool", v: !flag(key) }, label)}
    >
      <span class="sw" />
    </button>
  );
  const project = () => param("p") || state.projects[0]?.id || "";
  const link = (to: string) => (
    <a class="btn sm ghost" href={href(to)}>
      {t("set.open")}
    </a>
  );
  const days = () => {
    const v = item("cleanupPeriodDays")?.value;
    return v?.t === "number" ? v.v : 30;
  };
  const rows = (): Row[] => [
    {
      group: "look",
      title: t("set.lang"),
      hint: t("set.lang_h"),
      node: () => (
        <select
          class="select"
          aria-label={t("set.lang")}
          value={locale()}
          onChange={(e) => void setLocale(e.currentTarget.value as Locale, true)}
        >
          <option value="fr" selected={locale() === "fr"}>
            Français
          </option>
          <option value="en" selected={locale() === "en"}>
            English
          </option>
        </select>
      ),
    },
    {
      group: "look",
      title: t("set.theme"),
      hint: t("set.theme_h"),
      node: () => (
        <div class="seg" role="group" aria-label={t("set.theme")}>
          <For each={THEME_CHOICES}>
            {(c) => (
              <button type="button" aria-pressed={theme() === c} onClick={() => applyTheme(c)}>
                {t(`set.theme.${c}`)}
              </button>
            )}
          </For>
        </div>
      ),
    },
    {
      group: "look",
      title: t("set.motion"),
      hint: "",
      node: () => switchOf("prefersReducedMotion", t("set.motion")),
    },
    {
      group: "autonomy",
      title: t("set.autonomy"),
      hint: "",
      node: () => (
        <div class="rg-auto">
          <AutonomyPicker project={project()} note />
          <a href={href("/permissions", project())}>{t("set.autonomy_more")}</a>
        </div>
      ),
    },
    {
      group: "notif",
      title: t("set.n_need"),
      hint: t("set.n_need_h"),
      node: () => switchOf("notifications.push.question", t("set.n_need")),
    },
    {
      group: "notif",
      title: t("set.n_done"),
      hint: "",
      node: () => switchOf("notifications.push.batch", t("set.n_done")),
    },
    {
      group: "notif",
      title: t("set.n_fail"),
      hint: "",
      node: () => switchOf("notifications.push.failure", t("set.n_fail")),
    },
    {
      group: "notif",
      title: t("set.n_night"),
      hint: t("set.n_night_h"),
      node: () => switchOf("channels.quietHours", t("set.n_night")),
    },
    { group: "account", title: t("set.usage"), hint: t("set.usage_h"), node: () => link("/capacite") },
    { group: "account", title: t("set.journal"), hint: t("set.journal_h"), node: () => link("/journal") },
    { group: "account", title: t("set.projects"), hint: t("set.projects_h"), node: () => link("/projets") },
    {
      group: "privacy",
      title: t("set.keep"),
      hint: t("set.keep_h"),
      node: () => (
        <span class="num-in">
          <button
            type="button"
            aria-label={t("settings.less")}
            onClick={() =>
              save("cleanupPeriodDays", { t: "number", v: Math.max(1, days() - 10) }, t("set.keep"))
            }
          >
            −
          </button>
          <output>{days()}</output>
          <button
            type="button"
            aria-label={t("settings.more")}
            onClick={() => save("cleanupPeriodDays", { t: "number", v: days() + 10 }, t("set.keep"))}
          >
            +
          </button>
        </span>
      ),
    },
  ];
  const shown = (g: Group) =>
    rows().filter(
      (r) => r.group === g && (!q() || `${r.title} ${r.hint} ${groupName(g)}`.toLowerCase().includes(q())),
    );
  const none = () => !!q() && GROUPS.every((g) => shown(g).length === 0);
  return (
    <main class="page pg-set">
      <header class="page-head">
        <div>
          <h1>{t("set.title")}</h1>
        </div>
      </header>
      <label class="rg-q">
        <svg class="i" viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="11" cy="11" r="7" />
          <path d="m21 21-4.3-4.3" />
        </svg>
        <input
          type="search"
          placeholder={t("set.search")}
          aria-label={t("set.search")}
          value={query()}
          onInput={(e) => setQuery(e.currentTarget.value)}
        />
      </label>
      <Show when={doc.error}>
        <ErrorCard what={t("set.what")} retry={() => void refetch()} />
      </Show>
      <Show
        when={!none()}
        fallback={
          <div class="empty-big" role="status">
            <b>{t("set.none", { q: query() })}</b>
            <p>{t("set.none_h")}</p>
            <button class="btn" type="button" onClick={() => setPaletteOpen(true)}>
              {t("set.ask_me")}
            </button>
          </div>
        }
      >
        <div class="set-pills" role="group" aria-label={t("set.groups")}>
          <For each={GROUPS}>
            {(g) => (
              <a
                href={`#g-${g}`}
                hidden={shown(g).length === 0}
                onClick={(e) => {
                  e.preventDefault();
                  document.getElementById(`g-${g}`)?.scrollIntoView({ behavior: "smooth" });
                }}
              >
                {groupName(g)}
              </a>
            )}
          </For>
        </div>
        <Show
          when={doc() || doc.error}
          fallback={
            <div class="box set-skel" aria-busy="true">
              <For each={["40%", "100%", "70%", "90%"]}>{(w) => <Skeleton width={w} height="18px" />}</For>
            </div>
          }
        >
          <For each={GROUPS}>
            {(g) => (
              <Show when={shown(g).length > 0}>
                <section class="set-grp" id={`g-${g}`}>
                  <h2>{groupName(g)}</h2>
                  <div class="box">
                    <For each={shown(g)}>
                      {(r) => (
                        <div class="set-row">
                          <div class="lb">
                            <b>{r.title}</b>
                            <Show when={r.hint}>
                              <small>{r.hint}</small>
                            </Show>
                          </div>
                          <div class="ct">{r.node()}</div>
                        </div>
                      )}
                    </For>
                  </div>
                </section>
              </Show>
            )}
          </For>
        </Show>
        <details class="perm-adv set-adv" open={open()} onToggle={(e) => setOpen(e.currentTarget.open)}>
          <summary>{t("set.adv")}</summary>
          <p class="muted">{t("set.adv_note")}</p>
          <Show when={open()}>
            <Avance />
          </Show>
        </details>
      </Show>
    </main>
  );
}

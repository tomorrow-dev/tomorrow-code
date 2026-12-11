import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import type { MarketPlugin } from "../../gen/MarketPlugin";
import { t } from "../../i18n";
import { http } from "../../net";
import { createResource } from "../../resource";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { run } from "./skills";

async function offered(): Promise<MarketPlugin[]> {
  const res = await http("/api/marketplace");
  return res.ok ? ((await res.json()) as MarketPlugin[]) : [];
}

/** Installs skills from a git repository, a URL or a plugin of the known marketplaces. */
export default function SkillInstall(props: {
  project: string;
  onClose: () => void;
  onInstalled: () => void;
}) {
  const [plugins, { refetch }] = createResource(offered);
  const [source, setSource] = createSignal("");
  const [user, setUser] = createSignal(!props.project);
  const [busy, setBusy] = createSignal("");
  const [query, setQuery] = createSignal("");
  const keys = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));

  const install = async (from: string) => {
    if (!from.trim() || busy()) return;
    setBusy(from);
    const done = await run({
      cmd: "install_skill",
      source: from.trim(),
      project: user() ? null : props.project,
    });
    setBusy("");
    toast(done.text || (done.ok ? t("ext.installed") : t("ext.install_failed")), { ms: 6000 });
    if (!done.ok) return;
    props.onInstalled();
    void refetch();
  };
  const shown = () => {
    const q = query().trim().toLowerCase();
    return (plugins() ?? []).filter((p) => !q || `${p.id} ${p.description}`.toLowerCase().includes(q));
  };

  return (
    <div class="sheet-scrim" onClick={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="sheet sk-in" role="dialog" aria-label={t("ext.install")}>
        <div class="sheet-head">
          <code>{t("ext.install")}</code>
          <span class="sp" />
          <Show when={props.project}>
            <select
              name="scope"
              class="input"
              value={user() ? "user" : "project"}
              onChange={(e) => setUser(e.currentTarget.value === "user")}
            >
              <option value="project">{t("ext.scope_project", { p: props.project })}</option>
              <option value="user">{t("ext.scope_user")}</option>
            </select>
          </Show>
          <button class="btn ghost icon" type="button" title={t("ext.close")} onClick={props.onClose}>
            <Icon name="x" />
          </button>
        </div>
        <form
          class="sk-src"
          onSubmit={(e) => {
            e.preventDefault();
            void install(source());
          }}
        >
          <input
            name="install"
            class="input"
            placeholder={t("ext.install_ph")}
            spellcheck={false}
            value={source()}
            onInput={(e) => setSource(e.currentTarget.value)}
          />
          <button class="btn primary" type="submit" disabled={!!busy()}>
            {busy() === source() && busy() ? t("ext.installing") : t("ext.install_btn")}
          </button>
        </form>
        <small class="muted">{t("ext.install_hint")}</small>
        <div class="sec-h">
          <b>{t("ext.marketplace")}</b>
          <span class="muted">{plugins()?.length ?? 0}</span>
        </div>
        <Show when={(plugins()?.length ?? 0) > 6}>
          <input
            name="search"
            class="input"
            type="search"
            placeholder={t("ext.search")}
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
          />
        </Show>
        <div class="list">
          <For each={shown()} fallback={<div class="calm">{t("ext.marketplace_none")}</div>}>
            {(p) => (
              <div class="xr">
                <span class="nm">
                  <b>{p.id}</b>
                  <small>{p.description}</small>
                </span>
                <button class="btn sm" type="button" disabled={!!busy()} onClick={() => void install(p.id)}>
                  {busy() === p.id ? t("ext.installing") : t("ext.install_btn")}
                </button>
              </div>
            )}
          </For>
        </div>
      </div>
    </div>
  );
}

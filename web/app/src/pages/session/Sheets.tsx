import { createResource, createSignal, For, type JSX, onCleanup, onMount, Show } from "solid-js";
import { send } from "../../data";
import type { Effort } from "../../gen/Effort";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SkillShown } from "../../gen/SkillShown";
import { t } from "../../i18n";
import { modelPick, modelRows } from "../../models";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { accountRows, type DaemonAccount, type McpServer, mcpAction, mcpRows, skillRows } from "./context";

function Sheet(props: { title: string; onClose: () => void; children: JSX.Element }) {
  const keys = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));
  return (
    <div class="sheet-scrim">
      <div class="sheet" role="dialog" aria-label={props.title}>
        <div class="sheet-head">
          <code>{props.title}</code>
          <button
            class="btn ghost icon"
            type="button"
            title={t("session.close_preview")}
            onClick={props.onClose}
          >
            <Icon name="x" />
          </button>
        </div>
        {props.children}
      </div>
    </div>
  );
}

/** `/model`: the models of the provider, each with the efforts it takes, in one list. */
export function ModelSheet(props: { d: SessionDetail; onClose: () => void }) {
  const current = () => props.d.head.model;
  const pick = async (name: string, effort: Effort | "auto" | null) => {
    for (const command of modelPick(props.d.head.id, current(), name, effort)) await send(command);
    toast(t("session.t.model", { model: effort ? `${name} · ${effort}` : name }));
    props.onClose();
  };
  return (
    <Sheet title={t("session.model.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For each={modelRows(props.d.models, current())}>
          {(m) => (
            <li aria-current={m.name === current() ? "true" : undefined}>
              <button class="btn ghost" type="button" onClick={() => void pick(m.name, null)}>
                {m.name}
              </button>
              <Show when={m.efforts.length}>
                <span class="seg sm" role="group" aria-label={t("session.pill.effort")}>
                  <For each={["auto", ...m.efforts] as (Effort | "auto")[]}>
                    {(e) => (
                      <button type="button" onClick={() => void pick(m.name, e)}>
                        {e}
                      </button>
                    )}
                  </For>
                </span>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <div class="muted" style="padding:8px 16px">
        {props.d.head.account}
      </div>
    </Sheet>
  );
}

const SHOWN: SkillShown[] = ["on", "name_only", "user_invocable_only", "off"];

/** `/skills`: the skills of the session, their source and cost, and how each is shown. */
export function SkillsSheet(props: { d: SessionDetail; onClose: () => void }) {
  const show = (name: string, shown: SkillShown) =>
    void send({ cmd: "session", session: props.d.head.id, command: { type: "skill_shown", name, shown } });
  return (
    <Sheet title={t("session.skills.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For each={skillRows(props.d.commands)} fallback={<li class="muted">{t("session.skills.none")}</li>}>
          {(s) => (
            <li>
              <code>/{s.name}</code>
              <span class="muted">
                {s.source ?? ""} · {s.tokens ?? 0} tok
              </span>
              <select
                aria-label={s.name}
                value={s.shown ?? "on"}
                disabled={s.kind === "plugin"}
                onChange={(e) => show(s.name, e.currentTarget.value as SkillShown)}
              >
                <For each={SHOWN}>{(v) => <option value={v}>{v.replaceAll("_", "-")}</option>}</For>
              </select>
            </li>
          )}
        </For>
      </ul>
    </Sheet>
  );
}

async function loadMcp(): Promise<McpServer[]> {
  const res = await fetch("/api/v1/mcp").catch(() => null);
  return res?.ok ? ((await res.json()) as McpServer[]) : [];
}

/** `/mcp`: the MCP servers of the daemon, their state, and a restart or a cut for each. */
export function McpSheet(props: { onClose: () => void }) {
  const [servers, { refetch }] = createResource(loadMcp);
  const act = async (s: McpServer) => {
    const action = mcpAction(s);
    const res = await fetch(`/api/v1/mcp/${encodeURIComponent(s.name)}/${action}`, { method: "POST" }).catch(
      () => null,
    );
    if (!res?.ok) toast(t("session.mcp.failed", { name: s.name }));
    void refetch();
  };
  return (
    <Sheet title={t("session.mcp.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For each={mcpRows(servers() ?? [])} fallback={<li class="muted">{t("session.mcp.none")}</li>}>
          {(s) => (
            <li>
              <code>{s.name}</code>
              <span class="muted" title={s.error}>
                {s.scope ? `${s.scope} · ` : ""}
                {s.restarting ? `${s.status} (${s.restarting.attempt})` : s.status}
              </span>
              <button class="btn ghost" type="button" onClick={() => void act(s)}>
                {t(mcpAction(s) === "connect" ? "session.mcp.restart" : "session.mcp.disable")}
              </button>
            </li>
          )}
        </For>
      </ul>
    </Sheet>
  );
}

async function loadAccounts(): Promise<DaemonAccount[]> {
  const res = await fetch("/api/v1/account").catch(() => null);
  return res?.ok ? ((await res.json()) as DaemonAccount[]) : [];
}

const post = (path: string, body?: unknown) =>
  fetch(`/api/v1/account/${path}`, {
    method: "POST",
    headers: body ? { "content-type": "application/json" } : undefined,
    body: body ? JSON.stringify(body) : undefined,
  }).catch(() => null);

/** `/login` and `/logout`: the accounts of the daemon, a login by link and pasted code, a logout. */
export function AccountsSheet(props: { onClose: () => void }) {
  const [accounts, { refetch }] = createResource(loadAccounts);
  const [name, setName] = createSignal("");
  const [url, setUrl] = createSignal<string | null>(null);
  const [code, setCode] = createSignal("");
  const begin = async () => {
    const res = await post(`${encodeURIComponent(name())}/login`);
    if (res?.ok) setUrl(((await res.json()) as { url: string }).url);
    else toast(res ? await res.text() : t("session.accounts.failed"), { ms: 6000 });
  };
  const finish = async () => {
    const res = await post(`${encodeURIComponent(name())}/code`, { code: code().trim() });
    if (!res?.ok) return toast(res ? await res.text() : t("session.accounts.failed"), { ms: 6000 });
    toast(t("session.accounts.in", { name: name() }));
    setUrl(null);
    setCode("");
    void refetch();
  };
  const logout = async (a: DaemonAccount) => {
    const res = await post(`${encodeURIComponent(a.name)}/logout`);
    toast(res?.ok ? t("session.accounts.out", { name: a.name }) : t("session.accounts.failed"));
    void refetch();
  };
  return (
    <Sheet title={t("session.accounts.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For
          each={accountRows(accounts() ?? [])}
          fallback={<li class="muted">{t("session.accounts.none")}</li>}
        >
          {(a) => (
            <li>
              <code>{a.name}</code>
              <span class="muted">
                {a.provider} · {a.method} · {a.source}
              </span>
              <button class="btn ghost" type="button" onClick={() => void logout(a)}>
                {t("session.accounts.logout")}
              </button>
            </li>
          )}
        </For>
      </ul>
      <form
        class="pick-list"
        style="padding:8px 16px;display:flex;gap:8px;flex-wrap:wrap"
        onSubmit={(e) => {
          e.preventDefault();
          void (url() ? finish() : begin());
        }}
      >
        <Show
          when={url()}
          fallback={
            <input
              aria-label={t("session.accounts.name")}
              placeholder={t("session.accounts.name")}
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
          }
        >
          {(link) => (
            <>
              <a href={link()} target="_blank" rel="noopener noreferrer">
                {t("session.accounts.open")}
              </a>
              <input
                aria-label={t("session.accounts.code")}
                placeholder={t("session.accounts.code")}
                value={code()}
                onInput={(e) => setCode(e.currentTarget.value)}
              />
            </>
          )}
        </Show>
        <button class="btn" type="submit" disabled={url() ? !code().trim() : !name().trim()}>
          {t(url() ? "session.accounts.finish" : "session.accounts.login")}
        </button>
      </form>
    </Sheet>
  );
}

import { createSignal, For, type JSX, onCleanup, onMount, Show } from "solid-js";
import { refusal, send } from "../../data";
import { homePath } from "../../format";
import type { Command } from "../../gen/Command";
import type { Effort } from "../../gen/Effort";
import type { RuleBehavior } from "../../gen/RuleBehavior";
import type { RulePlace } from "../../gen/RulePlace";
import type { SandboxMode } from "../../gen/SandboxMode";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SkillShown } from "../../gen/SkillShown";
import { t } from "../../i18n";
import { AUTO_MODEL, effortName, modelPick, modelRows } from "../../models";
import { http, inFlight } from "../../net";
import { createResource } from "../../resource";
import { Icon } from "../../shell/Icon";
import { ask as confirm, toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
import {
  accountRows,
  byFile,
  type DaemonAccount,
  eventName,
  hooksByEvent,
  loadSettings,
  type McpServer,
  mcpAction,
  mcpRows,
  methodName,
  modelChoices,
  modelName,
  providerName,
  ruleSentence,
  rulesOf,
  sameModel,
  scopeName,
  skillRows,
  skillUse,
  statusName,
} from "./context";
import { ContextView } from "./Panel";
import { awaitModel } from "./store";

/** What a sheet asks the session for on opening: whether the daemon took it or refused it. */
function ask(request: () => Promise<string | null>) {
  const [failed, setFailed] = createSignal(false);
  const [done, setDone] = createSignal(false);
  const load = () => {
    setFailed(false);
    void request().then((why) => {
      setFailed(why !== null);
      setDone(true);
    });
  };
  onMount(load);
  return { failed, done, load };
}

/** A sheet of the session: its title in words, the command that opens it beside, and what it is about in a sentence. */
function Sheet(props: {
  title: string;
  command: string;
  about?: string;
  onClose: () => void;
  children: JSX.Element;
}) {
  const keys = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));
  return (
    <div class="sheet-scrim">
      <div class="sheet" role="dialog" aria-label={props.title}>
        <div class="sheet-head">
          <h2 class="sheet-title">{props.title}</h2>
          <span class="sheet-cmd">/{props.command}</span>
          <span class="grow" />
          <button
            class="btn ghost icon"
            type="button"
            title={t("session.close_preview")}
            onClick={props.onClose}
          >
            <Icon name="x" />
          </button>
        </div>
        <Show when={props.about}>
          <p class="sheet-about">{props.about}</p>
        </Show>
        {props.children}
      </div>
    </div>
  );
}

/** `/model`: the models of the provider, each with the efforts it takes, in one list. */
export function ModelSheet(props: { d: SessionDetail; onClose: () => void }) {
  const current = () => props.d.head.model;
  const pick = async (name: string, effort: Effort | "auto" | null) => {
    // A new model is said once the terminal took it (store.ts); an effort alone is said now.
    const same = name === current();
    if (!same && name !== AUTO_MODEL) awaitModel(props.d.head.id, current());
    for (const command of modelPick(props.d.head.id, current(), name, effort)) await send(command);
    if (same || name === AUTO_MODEL)
      toast(
        t("session.t.model", {
          model: effort ? `${modelName(name)} · ${effortName(effort)}` : modelName(name),
        }),
      );
    props.onClose();
  };
  return (
    <Sheet title={t("session.model.title")} command="model" onClose={props.onClose}>
      <div class="model-grid">
        <For each={modelChoices(modelRows(props.d.models, current()))}>
          {(m) => (
            <>
              <button
                class="btn ghost"
                type="button"
                aria-current={sameModel(m.name, current()) ? "true" : undefined}
                onClick={() => void pick(m.name, null)}
              >
                {modelName(m.name)}
              </button>
              <Show when={m.efforts.length} fallback={<span />}>
                <span class="seg sm" role="group" aria-label={t("session.pill.effort")}>
                  <For each={["auto", ...m.efforts] as (Effort | "auto")[]}>
                    {(e) => (
                      <button
                        type="button"
                        aria-pressed={
                          sameModel(m.name, current()) &&
                          e === (props.d.head.effort ?? current().split(" · ")[1] ?? "auto")
                        }
                        onClick={() => void pick(m.name, e)}
                      >
                        {effortName(e)}
                      </button>
                    )}
                  </For>
                </span>
              </Show>
            </>
          )}
        </For>
      </div>
    </Sheet>
  );
}

const SHOWN: SkillShown[] = ["on", "name_only", "user_invocable_only", "off"];

/** `/skills`: the skills of the session, their source and cost, and how each is shown. */
export function SkillsSheet(props: { d: SessionDetail; onClose: () => void }) {
  const show = (name: string, shown: SkillShown) =>
    void send({ cmd: "session", session: props.d.head.id, command: { type: "skill_shown", name, shown } });
  const asked = ask(() =>
    refusal({ cmd: "session", session: props.d.head.id, command: { type: "commands" } }),
  );
  return (
    <Sheet title={t("session.skills.title")} command="skills" onClose={props.onClose}>
      <Show when={asked.failed()}>
        <ErrorCard what={t("session.skills.what")} retry={asked.load} />
      </Show>
      <ul class="pick-list" hidden={asked.failed()}>
        <For
          each={skillRows(props.d.commands)}
          fallback={<li class="muted">{asked.done() ? t("session.skills.none") : "…"}</li>}
        >
          {(s) => (
            <li>
              <code>/{s.name}</code>
              <span class="muted">
                {s.source ?? ""} · {s.tokens ?? 0} tok · {skillUse(s)}
              </span>
              <select
                name="skill-shown"
                class="select"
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
  const res = await http("/api/v1/mcp").catch(() => null);
  return res?.ok ? ((await res.json()) as McpServer[]) : [];
}

/** `/mcp`: the MCP servers of the daemon, their state, and a restart or a cut for each. */
export function McpSheet(props: { onClose: () => void }) {
  const [servers, { refetch }] = createResource(loadMcp);
  const act = async (s: McpServer) => {
    const action = mcpAction(s);
    const res = await http(`/api/v1/mcp/${encodeURIComponent(s.name)}/${action}`, { method: "POST" }).catch(
      () => null,
    );
    void refetch();
  };
  return (
    <Sheet
      title={t("session.mcp.title")}
      command="mcp"
      about={t("session.mcp.about")}
      onClose={props.onClose}
    >
      <ul class="pick-list">
        <For each={mcpRows(servers() ?? [])} fallback={<li class="muted">{t("session.mcp.none")}</li>}>
          {(s) => (
            <li>
              <span class="grow">{s.name}</span>
              <span class="muted" title={s.error}>
                {[s.scope ? scopeName(s.scope) : "", statusName(s.status)].filter(Boolean).join(" · ")}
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
  const res = await http("/api/v1/account").catch(() => null);
  return res?.ok ? ((await res.json()) as DaemonAccount[]) : [];
}

const post = (path: string, body?: unknown) =>
  http(`/api/v1/account/${path}`, {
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
  };
  const finish = async () => {
    const res = await post(`${encodeURIComponent(name())}/code`, { code: code().trim() });
    if (!res?.ok) return;
    toast(t("session.accounts.in", { name: name() }));
    setUrl(null);
    setCode("");
    void refetch();
  };
  const [sending, submit] = inFlight(() => (url() ? finish() : begin()));
  const logout = async (a: DaemonAccount) => {
    const sure = await confirm(t("session.accounts.logout_confirm", { name: a.name }), {
      choices: [t("session.accounts.logout_do", { name: a.name })],
    });
    if (!sure) return;
    const res = await post(`${encodeURIComponent(a.name)}/logout`);
    if (res?.ok) toast(t("session.accounts.out", { name: a.name }));
    void refetch();
  };
  return (
    <Sheet
      title={t("session.accounts.title")}
      command="login"
      about={t("session.accounts.about")}
      onClose={props.onClose}
    >
      <ul class="pick-list">
        <For
          each={accountRows(accounts() ?? [])}
          fallback={<li class="muted">{t("session.accounts.none")}</li>}
        >
          {(a) => (
            <li>
              <span class="grow">{a.name}</span>
              <span class="muted">
                {[providerName(a.provider), methodName(a.method)].filter(Boolean).join(" · ")}
              </span>
              <button class="btn ghost" type="button" onClick={() => void logout(a)}>
                {t("session.accounts.logout")}
              </button>
            </li>
          )}
        </For>
      </ul>
      <form
        class="pick-list sheet-form"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <Show
          when={url()}
          fallback={
            <input
              name="account-name"
              class="input"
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
                name="account-code"
                class="input"
                aria-label={t("session.accounts.code")}
                placeholder={t("session.accounts.code")}
                value={code()}
                onInput={(e) => setCode(e.currentTarget.value)}
              />
            </>
          )}
        </Show>
        <button
          class="btn"
          type="submit"
          disabled={sending() || (url() ? !code().trim() : !name().trim())}
          aria-busy={sending()}
        >
          {t(url() ? "session.accounts.finish" : "session.accounts.login")}
        </button>
      </form>
    </Sheet>
  );
}

const MODES: SandboxMode[] = ["auto_allow", "regular", "off"];

/** `/sandbox`: the sandbox of the session's folder, its mode, override and excluded commands. */
export function SandboxSheet(props: { d: SessionDetail; onClose: () => void }) {
  const [settings, { refetch }] = createResource(() => props.d.head.id, loadSettings);
  const act = async (command: Command) => {
    if (await send(command)) void refetch();
  };
  let field: HTMLInputElement | undefined;
  return (
    <Sheet
      title={t("session.sandbox.title")}
      command="sandbox"
      about={t("session.sandbox.about")}
      onClose={props.onClose}
    >
      <Show when={settings()?.sandbox} fallback={<p class="muted pick-list">{t("session.settings.none")}</p>}>
        {(s) => (
          <ul class="pick-list">
            <li>
              <span class="seg sm" role="group" aria-label={t("session.sandbox.mode")}>
                <For each={MODES}>
                  {(m) => (
                    <button
                      type="button"
                      aria-pressed={
                        (props.d.head.sandbox ?? s().mode.replace("_", "-")) === m.replace("_", "-")
                      }
                      onClick={() =>
                        void act({
                          cmd: "session",
                          session: props.d.head.id,
                          command: { type: "sandbox", mode: m.replace("_", "-") },
                        })
                      }
                    >
                      {t(`session.sandbox.m_${m}`)}
                    </button>
                  )}
                </For>
              </span>
            </li>
            <li>
              <label>
                <input
                  name="sandbox-strict"
                  type="checkbox"
                  checked={s().strict}
                  onChange={(e) => void act({ cmd: "set_sandbox_strict", strict: e.currentTarget.checked })}
                />{" "}
                {t("session.sandbox.strict")}
              </label>
            </li>
            <For each={s().excluded}>
              {(p) => (
                <li>
                  <code>{p}</code>
                </li>
              )}
            </For>
            <li>
              <form
                class="sheet-form"
                onSubmit={(e) => {
                  e.preventDefault();
                  const pattern = field?.value.trim();
                  if (pattern) void act({ cmd: "exclude_sandbox_command", pattern });
                  if (field) field.value = "";
                }}
              >
                <input
                  name="sandbox-exclude"
                  ref={field}
                  class="input"
                  placeholder={t("session.sandbox.exclude")}
                  aria-label={t("session.sandbox.exclude")}
                />
              </form>
            </li>
            <Show when={s().reason}>
              <li class="muted">{s().reason}</li>
            </Show>
          </ul>
        )}
      </Show>
    </Sheet>
  );
}

const BEHAVIORS: RuleBehavior[] = ["allow", "ask", "deny"];

/** `/permissions`: the rules in force by behavior, each with its file; add one, remove one. */
export function PermissionsSheet(props: { d: SessionDetail; onClose: () => void }) {
  const session = () => props.d.head.id;
  const [settings, { refetch }] = createResource(session, loadSettings);
  const [behavior, setBehavior] = createSignal<RuleBehavior>("allow");
  const [place, setPlace] = createSignal<RulePlace>("local");
  const act = async (command: Command) => {
    if (await send(command)) void refetch();
  };
  let field: HTMLInputElement | undefined;
  return (
    <Sheet
      title={t("session.permissions.title")}
      command="permissions"
      about={t("session.permissions.about")}
      onClose={props.onClose}
    >
      <ul class="pick-list">
        <For each={BEHAVIORS}>
          {(b) => (
            <>
              <li class="sheet-group">{t(`session.permissions.${b}`)}</li>
              <For each={byFile(rulesOf(settings()?.rules ?? [], b))} fallback={<li class="muted">—</li>}>
                {([file, rules]) => (
                  <>
                    <li class="sheet-file">{homePath(file)}</li>
                    <For each={rules}>
                      {(r) => (
                        <li class="rule">
                          <span class="grow">{ruleSentence(r.rule)}</span>
                          <code class="muted">{r.rule}</code>
                          <button
                            class="btn ghost icon"
                            type="button"
                            title={t("session.permissions.remove")}
                            onClick={() =>
                              void act({ cmd: "remove_permission_rule", session: session(), rule: r.rule })
                            }
                          >
                            <Icon name="x" />
                          </button>
                        </li>
                      )}
                    </For>
                  </>
                )}
              </For>
            </>
          )}
        </For>
        <li class="sheet-group">{t("session.permissions.add")}</li>
        <li>
          <form
            class="sheet-form"
            onSubmit={(e) => {
              e.preventDefault();
              const rule = field?.value.trim();
              if (rule)
                void act({
                  cmd: "add_permission_rule",
                  session: session(),
                  behavior: behavior(),
                  rule,
                  place: place(),
                });
              if (field) field.value = "";
            }}
          >
            <select
              name="behavior"
              class="select"
              aria-label={t("session.permissions.behavior")}
              onChange={(e) => setBehavior(e.currentTarget.value as RuleBehavior)}
            >
              <For each={BEHAVIORS}>{(b) => <option value={b}>{t(`session.permissions.${b}`)}</option>}</For>
            </select>
            <input
              name="rule"
              ref={field}
              class="input"
              placeholder="Bash(npm test:*)"
              aria-label={t("session.permissions.add")}
            />
            <select
              name="place"
              class="select"
              aria-label={t("session.permissions.place")}
              onChange={(e) => setPlace(e.currentTarget.value as RulePlace)}
            >
              <option value="local">{t("session.scope.local")}</option>
              <option value="user">{t("session.scope.user")}</option>
            </select>
          </form>
        </li>
        <Show when={settings()?.directories.length}>
          <li class="sheet-group">{t("session.permissions.dirs")}</li>
          <For each={settings()?.directories ?? []}>{(d) => <li class="muted">{homePath(d)}</li>}</For>
        </Show>
      </ul>
    </Sheet>
  );
}

/** `/hooks`: the hooks of the settings files by event and matcher, with their source; read only. */
export function HooksSheet(props: { d: SessionDetail; onClose: () => void }) {
  const [settings] = createResource(() => props.d.head.id, loadSettings);
  return (
    <Sheet
      title={t("session.hooks.title")}
      command="hooks"
      about={t("session.hooks.about")}
      onClose={props.onClose}
    >
      <ul class="pick-list">
        <For
          each={hooksByEvent(settings()?.hooks ?? [])}
          fallback={<li class="muted">{t("session.hooks.none")}</li>}
        >
          {([event, hooks]) => (
            <>
              <li class="sheet-group">
                <span class="grow">{eventName(event)}</span>
                <code class="muted">{event}</code>
              </li>
              <For each={hooks}>
                {(h) => (
                  <li title={homePath(h.file)}>
                    <span class="muted">{h.matcher === "*" ? t("session.hooks.any") : h.matcher}</span>
                    <code class="grow">{h.handler.replace(/^command:\s*/, "")}</code>
                    <span class="muted">{scopeName(h.source)}</span>
                  </li>
                )}
              </For>
            </>
          )}
        </For>
      </ul>
    </Sheet>
  );
}

/** `/context`: the map of the request, the cache and what the cost model decided, in a full page. */
export function ContextSheet(props: { d: SessionDetail; onClose: () => void }) {
  const asked = ask(() =>
    refusal({ cmd: "session", session: props.d.head.id, command: { type: "context" } }),
  );
  const c = () => props.d.context;
  const detail = () => c().detail;
  const n = (v: number) => v.toLocaleString("fr-FR");
  const cents = (v: number) => `${v < 0 ? "-" : ""}${(Math.abs(v) / 100).toFixed(2)} $`;
  return (
    <Sheet title={t("session.ctx.title")} command="context" onClose={props.onClose}>
      <Show when={asked.failed()}>
        <ErrorCard what={t("session.ctx.what")} retry={asked.load} />
      </Show>
      <Show when={!asked.failed() && c().total_k > 0}>
        <ContextView c={c()} session={props.d.head.id} />
      </Show>
      <Show when={detail()}>
        {(d) => (
          <ul class="pick-list">
            <li>
              <span>{t("session.ctx.window")}</span>
              <span class="num">{n(d().window)}</span>
            </li>
            <Show when={d().measured != null}>
              <li>
                <span>{t("session.ctx.measured")}</span>
                <span class="num">{n(d().measured ?? 0)}</span>
              </li>
            </Show>
            <li>
              <span>{t("session.ctx.hit")}</span>
              <span class="num">{d().hit_pct != null ? `${d().hit_pct} %` : "–"}</span>
            </li>
            <li>
              <span>{t("session.ctx.saved")}</span>
              <span class="num">
                {d().saved_cents != null ? cents(d().saved_cents ?? 0) : t("session.ctx.unpriced")}
              </span>
            </li>
            <Show when={d().reprocessed > 0}>
              <li>
                <span>{t("session.ctx.reprocessed")}</span>
                <span class="num">{n(d().reprocessed)}</span>
              </li>
            </Show>
            <li>
              <span>{t("session.ctx.bounded")}</span>
              <span class="num">
                {d().bounded
                  ? t("session.ctx.bounded_n", { n: d().bounded, tokens: n(d().bounded_tokens) })
                  : "–"}
              </span>
            </li>
            <Show when={d().relays_lost > 0}>
              <li>
                <span>{t("session.ctx.relays_lost")}</span>
                <span class="num">{d().relays_lost}</span>
              </li>
            </Show>
            <Show when={d().decisions.length}>
              <li>
                <strong>{t("session.ctx.decisions")}</strong>
              </li>
              <For each={d().decisions}>
                {(x) => (
                  <li>
                    <code>
                      {x.action} ({x.reason})
                    </code>
                    <span>
                      {t("session.ctx.at", { tokens: n(x.prompt) })}
                      {x.cold ? ` · ${t("session.ctx.cold")}` : ""}
                      {x.odds_pct != null ? ` · ${t("session.ctx.odds", { pct: x.odds_pct })}` : ""}
                      {x.saves != null ? ` · ${t("session.ctx.saves", { tokens: n(x.saves) })}` : ""}
                      {x.pays_back != null ? ` · ${t("session.ctx.pays_back", { n: x.pays_back })}` : ""}
                    </span>
                  </li>
                )}
              </For>
            </Show>
          </ul>
        )}
      </Show>
    </Sheet>
  );
}

/** `/memory`: the instruction and memory files of the session; one opens in an editor and saves. */
export function MemorySheet(props: { d: SessionDetail; onClose: () => void }) {
  const [settings, { refetch }] = createResource(() => props.d.head.id, loadSettings);
  const [open, setOpen] = createSignal<string | null>(null);
  let area: HTMLTextAreaElement | undefined;
  const save = async (path: string) => {
    const text = area?.value ?? "";
    if (await send({ cmd: "save_memory_file", session: props.d.head.id, path, text })) {
      toast(t("session.memory.saved"));
      setOpen(null);
      void refetch();
    }
  };
  const setAuto = async (on: boolean) => {
    if (await send({ cmd: "set_auto_memory", session: props.d.head.id, on })) {
      toast(t(on ? "session.memory.auto_on" : "session.memory.auto_off"), { ms: 3000 });
      void refetch();
    }
  };
  return (
    <Sheet
      title={t("session.memory.title")}
      command="memory"
      about={t("session.memory.about")}
      onClose={props.onClose}
    >
      <ul class="pick-list">
        <For each={settings()?.memory ?? []}>
          {(f) => (
            <>
              <li aria-current={open() === f.path ? "true" : undefined}>
                <button
                  class="btn ghost"
                  type="button"
                  onClick={() => setOpen(open() === f.path ? null : f.path)}
                >
                  {homePath(f.path)}
                </button>
                <span class="muted">
                  {[
                    scopeName(f.scope),
                    f.text == null
                      ? t("session.memory.missing")
                      : t("session.memory.lines", { n: f.text.split("\n").length }),
                  ].join(" · ")}
                </span>
              </li>
              <Show when={open() === f.path}>
                <li>
                  <textarea
                    name="memory"
                    ref={area}
                    class="textarea memory-text"
                    rows={12}
                    aria-label={f.path}
                  >
                    {f.text ?? ""}
                  </textarea>
                </li>
                <li>
                  <button class="btn" type="button" onClick={() => void save(f.path)}>
                    {t("session.memory.save")}
                  </button>
                </li>
              </Show>
            </>
          )}
        </For>
        <Show when={settings()}>
          {(s) => (
            <li>
              <label>
                <input
                  name="auto-memory"
                  type="checkbox"
                  checked={s().auto_memory != null}
                  onChange={(e) => void setAuto(e.currentTarget.checked)}
                />{" "}
                {t("session.memory.auto")}
              </label>
              <span class="muted">{homePath(s().auto_memory ?? "")}</span>
            </li>
          )}
        </Show>
      </ul>
    </Sheet>
  );
}

import { createSignal, For, type JSX, Show } from "solid-js";
import type { McpScope } from "../../gen/McpScope";
import type { McpServer } from "../../gen/McpServer";
import type { Key } from "../../i18n";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { Panel } from "../../ui/Panel";
import { run } from "./skills";

type Kind = "stdio" | "url" | "json";
type Field = "name" | "command" | "env" | "url" | "headers" | "json";

const KINDS: { kind: Kind; label: Key }[] = [
  { kind: "stdio", label: "ext.mcp_kind_stdio" },
  { kind: "url", label: "ext.mcp_kind_url" },
  { kind: "json", label: "ext.mcp_kind_json" },
];
const SCOPES: { scope: McpScope; label: Key }[] = [
  { scope: "local", label: "ext.mcp_scope_local" },
  { scope: "project", label: "ext.mcp_scope_project" },
  { scope: "user", label: "ext.mcp_scope_user" },
];

/** A command line split as a shell would: quotes keep spaces, a backslash escapes the next character. */
function words(line: string): string[] {
  const out: string[] = [];
  let word = "";
  let started = false;
  let quote = "";
  for (let i = 0; i < line.length; i++) {
    let c = line[i] as string;
    if (c === "\\" && quote !== "'" && i + 1 < line.length) c = line[++i] as string;
    else if (quote && c === quote) {
      quote = "";
      continue;
    } else if (!quote && (c === '"' || c === "'")) {
      quote = c;
      started = true;
      continue;
    } else if (!quote && /\s/.test(c)) {
      if (started) out.push(word);
      word = "";
      started = false;
      continue;
    }
    word += c;
    started = true;
  }
  if (started) out.push(word);
  return out;
}

const lines = (text: string) =>
  text
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);

/** The field a refusal of the daemon (the words of `tmrw mcp add`) is about. */
function fieldOf(text: string, kind: Kind): Field {
  if (/Invalid name|already exists/.test(text))
    return kind === "json" && /^[\w-]+: /.test(text) ? "json" : "name";
  if (/environment variable/i.test(text)) return "env";
  if (/header/i.test(text)) return "headers";
  if (kind === "json") return "json";
  return kind === "url" ? "url" : "command";
}

/** `tmrw mcp add` in a panel: a command, an address or a pasted JSON, for this project or every one. */
export default function McpAdd(props: { project: string; onClose: () => void; onAdded: () => void }) {
  const [kind, setKind] = createSignal<Kind>("stdio");
  const [scope, setScope] = createSignal<McpScope>(props.project ? "local" : "user");
  const [name, setName] = createSignal("");
  const [command, setCommand] = createSignal("");
  const [env, setEnv] = createSignal("");
  const [url, setUrl] = createSignal("");
  const [sse, setSse] = createSignal(false);
  const [headers, setHeaders] = createSignal("");
  const [json, setJson] = createSignal("");
  const [errors, setErrors] = createSignal<Partial<Record<Field, string>>>({});
  const [busy, setBusy] = createSignal(false);

  /** A pasted `{"mcpServers": …}` names its servers itself. */
  const block = () => {
    try {
      const v = JSON.parse(json()) as unknown;
      return !!v && typeof v === "object" && "mcpServers" in v;
    } catch {
      return false;
    }
  };
  const needsName = () => kind() !== "json" || !block();

  const check = (): Partial<Record<Field, string>> => {
    const bad: Partial<Record<Field, string>> = {};
    const n = name().trim();
    if (needsName() && !n) bad.name = t("ext.mcp_err_name");
    else if (needsName() && !/^[\w-]+$/.test(n)) bad.name = t("ext.mcp_err_name_chars");
    if (kind() === "stdio") {
      if (words(command()).length === 0) bad.command = t("ext.mcp_err_command");
      if (lines(env()).some((l) => !/^[^=\s]+=/.test(l))) bad.env = t("ext.mcp_err_env");
    }
    if (kind() === "url") {
      if (!/^https?:\/\/\S+$/.test(url().trim())) bad.url = t("ext.mcp_err_url");
      if (lines(headers()).some((l) => !/^[^:\s]+:/.test(l))) bad.headers = t("ext.mcp_err_header");
    }
    if (kind() === "json") {
      try {
        const v = JSON.parse(json()) as unknown;
        if (!v || typeof v !== "object" || Array.isArray(v)) bad.json = t("ext.mcp_err_json_object");
      } catch (e) {
        bad.json = t("ext.mcp_err_json", {
          e: e instanceof Error ? e.message : String(e),
        });
      }
    }
    return bad;
  };

  const server = (): McpServer => {
    if (kind() === "stdio") {
      const [cmd = "", ...args] = words(command());
      return { transport: "stdio", command: cmd, args, env: lines(env()) };
    }
    if (kind() === "url")
      return {
        transport: sse() ? "sse" : "http",
        url: url().trim(),
        headers: lines(headers()),
      };
    return { transport: "json", json: json() };
  };

  const submit = async () => {
    if (busy()) return;
    const bad = check();
    setErrors(bad);
    if (Object.keys(bad).length > 0) return;
    setBusy(true);
    const done = await run({
      cmd: "add_mcp_server",
      name: name().trim(),
      project: scope() === "user" ? null : props.project,
      scope: scope(),
      server: server(),
    });
    setBusy(false);
    if (!done.ok) {
      const text = done.text || t("ext.mcp_add_failed");
      return setErrors({ [fieldOf(text, kind())]: text });
    }
    toast(needsName() ? t("ext.mcp_added", { name: name().trim() }) : t("ext.mcp_added_many"));
    props.onAdded();
    props.onClose();
  };

  /** A labelled field, its error under it in place of the hint. */
  const field = (f: Field, label: Key, input: JSX.Element, hint?: Key) => (
    <label class="field" classList={{ bad: !!errors()[f] }}>
      <span>{t(label)}</span>
      {input}
      <Show when={errors()[f]} fallback={hint ? <small>{t(hint)}</small> : null}>
        {(e) => (
          <small class="mcp-err" role="alert">
            {e()}
          </small>
        )}
      </Show>
    </label>
  );
  const edit = (f: Field, set: (v: string) => void) => (e: { currentTarget: { value: string } }) => {
    set(e.currentTarget.value);
    if (errors()[f]) setErrors((x) => ({ ...x, [f]: undefined }));
  };

  return (
    <Panel open onClose={props.onClose} title={t("ext.mcp_add")}>
      <form
        class="mcp-add"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <div class="seg" role="group" aria-label={t("ext.mcp_kind")}>
          <For each={KINDS}>
            {(k) => (
              <button type="button" aria-pressed={kind() === k.kind} onClick={() => setKind(k.kind)}>
                {t(k.label)}
              </button>
            )}
          </For>
        </div>
        <Show when={needsName()}>
          {field(
            "name",
            "ext.mcp_name",
            <input
              class="input mono"
              name="name"
              spellcheck={false}
              placeholder={t("ext.mcp_name_ph")}
              aria-invalid={!!errors().name}
              value={name()}
              onInput={edit("name", setName)}
            />,
          )}
        </Show>
        <Show when={kind() === "stdio"}>
          {field(
            "command",
            "ext.mcp_command",
            <input
              class="input mono"
              name="command"
              spellcheck={false}
              placeholder={t("ext.mcp_command_ph")}
              aria-invalid={!!errors().command}
              value={command()}
              onInput={edit("command", setCommand)}
            />,
            "ext.mcp_command_hint",
          )}
          {field(
            "env",
            "ext.mcp_env",
            <textarea
              class="textarea mono"
              name="env"
              rows="3"
              spellcheck={false}
              placeholder={t("ext.mcp_env_ph")}
              aria-invalid={!!errors().env}
              value={env()}
              onInput={edit("env", setEnv)}
            />,
            "ext.mcp_env_hint",
          )}
        </Show>
        <Show when={kind() === "url"}>
          {field(
            "url",
            "ext.mcp_url",
            <input
              class="input mono"
              name="url"
              type="url"
              spellcheck={false}
              placeholder={t("ext.mcp_url_ph")}
              aria-invalid={!!errors().url}
              value={url()}
              onInput={edit("url", setUrl)}
            />,
          )}
          <div class="field">
            <span>{t("ext.mcp_protocol")}</span>
            <div class="seg" role="group" aria-label={t("ext.mcp_protocol")}>
              <button type="button" aria-pressed={!sse()} onClick={() => setSse(false)}>
                {t("ext.mcp_http")}
              </button>
              <button type="button" aria-pressed={sse()} onClick={() => setSse(true)}>
                {t("ext.mcp_sse")}
              </button>
            </div>
            <small>{t("ext.mcp_protocol_hint")}</small>
          </div>
          {field(
            "headers",
            "ext.mcp_headers",
            <textarea
              class="textarea mono"
              name="headers"
              rows="3"
              spellcheck={false}
              placeholder={t("ext.mcp_headers_ph")}
              aria-invalid={!!errors().headers}
              value={headers()}
              onInput={edit("headers", setHeaders)}
            />,
            "ext.mcp_headers_hint",
          )}
        </Show>
        <Show when={kind() === "json"}>
          {field(
            "json",
            "ext.mcp_json",
            <textarea
              class="textarea mono"
              name="json"
              rows="10"
              spellcheck={false}
              placeholder={t("ext.mcp_json_ph")}
              aria-invalid={!!errors().json}
              value={json()}
              onInput={edit("json", setJson)}
            />,
            "ext.mcp_json_hint",
          )}
        </Show>
        <Show when={props.project} fallback={<small class="muted">{t("ext.mcp_scope_user_only")}</small>}>
          <div class="field">
            <span>{t("ext.mcp_scope")}</span>
            <div class="seg" role="group" aria-label={t("ext.mcp_scope")}>
              <For each={SCOPES}>
                {(s) => (
                  <button type="button" aria-pressed={scope() === s.scope} onClick={() => setScope(s.scope)}>
                    {t(s.label)}
                  </button>
                )}
              </For>
            </div>
            <small>{t(`ext.mcp_scope_${scope()}_hint`)}</small>
          </div>
        </Show>
        <div class="mcp-acts">
          <button class="btn ghost" type="button" onClick={props.onClose}>
            {t("ext.cancel")}
          </button>
          <button class="btn primary" type="submit" disabled={busy()}>
            {busy() ? t("ext.mcp_adding") : t("ext.mcp_add_btn")}
          </button>
        </div>
      </form>
    </Panel>
  );
}

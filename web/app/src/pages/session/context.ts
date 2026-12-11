import type { CommandEntry } from "../../gen/CommandEntry";
import type { ContextCache } from "../../gen/ContextCache";
import type { HookRow } from "../../gen/HookRow";
import type { PermissionMode } from "../../gen/PermissionMode";
import type { PermissionRuleRow } from "../../gen/PermissionRuleRow";
import type { RuleBehavior } from "../../gen/RuleBehavior";
import type { SessionSettings } from "../../gen/SessionSettings";
import { t } from "../../i18n";
import { effortName } from "../../models";
import { http } from "../../net";

/** The footer line of each permission mode, as Claude Code words it. */
export const FOOTMODE: Record<PermissionMode, `session.footmode.${string}`> = {
  ask: "session.footmode.ask",
  accept_edits: "session.footmode.accept_edits",
  auto: "session.footmode.auto",
  bypass: "session.footmode.bypass",
  plan: "session.footmode.plan",
};

/** The share of the input tokens the cache served, in percent; `null` before any call. */
export function cacheHit(c: ContextCache): number | null {
  const total = c.read_k + c.written_k + c.input_k;
  return total ? Math.round((c.read_k * 100) / total) : null;
}

/** The causes of the misses, most frequent first: `first_turn ×2 · ttl_expired`. */
export const missLine = (c: ContextCache): string =>
  [...c.misses]
    .sort((a, b) => b.count - a.count)
    .map((m) => (m.count > 1 ? `${m.cause} ×${m.count}` : m.cause))
    .join(" · ");

/** The live state of an MCP server, from `/api/v1/mcp`. */
export type McpServer = {
  name: string;
  status: string;
  scope?: string;
  restarting?: { attempt: number; next_in_s: number | null };
  error?: string;
};

/** The servers of `/mcp`: those that need a hand first, then by name. */
export const mcpRows = (servers: McpServer[]): McpServer[] =>
  [...servers].sort(
    (a, b) => Number(b.status === "failed") - Number(a.status === "failed") || a.name.localeCompare(b.name),
  );

/** What `/mcp` offers for a server: enable a cut one, cut a live one, restart the rest. */
export const mcpAction = (s: McpServer): "connect" | "disconnect" =>
  s.status === "connected" ? "disconnect" : "connect";

/** An account of the daemon, from `/api/v1/account`: no secret, only where its tokens are. */
export type DaemonAccount = { name: string; provider: string; method: string; source: string };

/** The accounts of `/login` and `/logout`, by provider then name. */
export const accountRows = (accounts: DaemonAccount[]): DaemonAccount[] =>
  [...accounts].sort((a, b) => a.provider.localeCompare(b.provider) || a.name.localeCompare(b.name));

/** The command after a leading `!`; `null` for anything else, or a bare `!`. */
export const shellCommand = (text: string): string | null => {
  const m = /^!\s*([\s\S]+)$/.exec(text.trim());
  return m?.[1]?.trim() || null;
};

/** What a `!` run printed, its error output after, cut to its last `max` lines. */
export const shellOutput = (reply: { stdout: string; stderr: string }, max = 200): string => {
  const lines = `${reply.stdout}${reply.stderr}`.trimEnd().split("\n");
  return lines.length > max ? ["…", ...lines.slice(-max)].join("\n") : lines.join("\n");
};

/** What the user's `statusLine` is asked again on: a turn, a state, a model, a mode, the cost. */
export const statusKey = (
  h: { id: string; state: string; model: string; permission: string; cost: string },
  turns: number,
) => [h.id, turns, h.state, h.model, h.permission, h.cost].join("|");

/** The skills of `/skills`: those with a visibility, the most costly first. */
export const skillRows = (commands: CommandEntry[]): CommandEntry[] =>
  commands.filter((c) => c.shown != null).sort((a, b) => (b.tokens ?? 0) - (a.tokens ?? 0));

/** What `/skills` says of the use of a skill: its uses in the project and the day of the last one. */
export function skillUse(s: CommandEntry, now = Date.now()): string {
  const days = s.last_used_ms == null ? null : Math.max(0, Math.floor((now - s.last_used_ms) / 86_400_000));
  const last = days == null ? "" : `${days}d`;
  return [`${s.uses ?? 0}×`, last].filter(Boolean).join(" · ");
}

/** What the folder of the session sets, for `/sandbox` and `/permissions`; `null` when unknown. */
export async function loadSettings(session: string): Promise<SessionSettings | null> {
  const res = await http(`/api/session/settings?${new URLSearchParams({ id: session })}`).catch(() => null);
  return res?.ok ? ((await res.json()) as SessionSettings) : null;
}

/** The rules of `/permissions`, by behavior, in the order of the files. */
export const rulesOf = (rules: PermissionRuleRow[], behavior: RuleBehavior): PermissionRuleRow[] =>
  rules.filter((r) => r.behavior === behavior);

/** The hooks of `/hooks`, by event in the order first met, each event's hooks in file order. */
export function hooksByEvent(hooks: HookRow[]): [string, HookRow[]][] {
  const by = new Map<string, HookRow[]>();
  for (const h of hooks) by.set(h.event, [...(by.get(h.event) ?? []), h]);
  return [...by];
}

const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1);

/** A model as a person says it: `claude-sonnet-5-5` is « Sonnet 5.5 », `gpt-5.2-codex` « GPT-5.2 Codex ». What
 * follows ` · ` (an effort the host appended) is kept, in words. */
export function modelName(id: string): string {
  const [name = "", ...rest] = id.split(" · ");
  const claude = /^(?:claude-)?(opus|sonnet|haiku|fable)-(\d+)(?:[-.](\d+))?/i.exec(name);
  const gpt = /^gpt-([\d.]+)(?:-(.+))?$/i.exec(name);
  const nice = claude
    ? `${cap(claude[1] ?? "")} ${claude[2]}${claude[3] ? `.${claude[3]}` : ""}`
    : gpt
      ? `GPT-${gpt[1]}${gpt[2] ? ` ${gpt[2].split("-").map(cap).join(" ")}` : ""}`
      : name.includes("-")
        ? name.split("-").map(cap).join(" ")
        : cap(name);
  return [nice, ...rest.map(effortName)].join(" · ");
}

/** The cost of a session, or nothing when it is zero (« $0.00 » on a subscription says nothing). */
export const spent = (cost: string): string | null =>
  /^\$?\s?0+([.,]0+)?\s?\$?$/.test(cost.trim()) ? null : cost;

/** The text of `session.<group>.<value>` when the catalog has one, else the value as it came. */
const named = (group: string, value: string): string => {
  const key = `session.${group}.${value.toLowerCase().replace(/[^a-z]+/g, "_")}`;
  const text = t(key as never);
  return text === key ? value : text;
};

/** Where a setting comes from (`user`, `project`, `local`…), in words. */
export const scopeName = (scope: string) => named("scope", scope);
/** The state of an MCP server (`connected`, `failed`…), in words. */
export const statusName = (status: string) => named("mcp_state", status);
/** How an account signs in (`oauth`, `api_key`…), in words. */
export const methodName = (method: string) => named("accounts.method", method);
/** A provider as its brand writes it. */
export const providerName = (provider: string) =>
  ({ anthropic: "Anthropic", openai: "OpenAI", gemini: "Gemini", google: "Google" })[provider] ?? provider;
/** A hook event (`PreToolUse`…) as the moment it fires. */
export const eventName = (event: string) => named("hooks.on", event);

/** The rules of a behavior by the file they come from, each file once, in the order first met. */
export function byFile(rules: PermissionRuleRow[]): [string, PermissionRuleRow[]][] {
  const by = new Map<string, PermissionRuleRow[]>();
  for (const r of rules) by.set(r.origin, [...(by.get(r.origin) ?? []), r]);
  return [...by];
}

/** A permission rule said as a sentence: `Bash(npm test:*)` is « Lancer « npm test … » ». */
export function ruleSentence(rule: string): string {
  const m = /^([\w-]+)(?:\((.*)\))?$/.exec(rule.trim());
  if (!m) return rule;
  const tool = m[1] ?? "";
  const arg = m[2]?.replace(/:\*$|\s\*$/, " …");
  if (tool.startsWith("mcp__")) {
    const [, server = "", name = ""] = tool.split("__");
    return name
      ? t("session.rule.mcp_tool", { tool: name.replaceAll("_", " "), server })
      : t("session.rule.mcp", { server });
  }
  const say = (key: string, vars: Record<string, string> = {}) => t(key as never, vars);
  switch (tool) {
    case "Bash":
      return arg ? say("session.rule.bash", { cmd: arg }) : say("session.rule.bash_all");
    case "Read":
    case "Glob":
    case "Grep":
      return arg ? say("session.rule.read", { path: arg }) : say("session.rule.read_all");
    case "Edit":
    case "Write":
    case "MultiEdit":
    case "NotebookEdit":
      return arg ? say("session.rule.edit", { path: arg }) : say("session.rule.edit_all");
    case "WebFetch":
      return arg
        ? say("session.rule.fetch", { site: arg.replace(/^domain:/, "") })
        : say("session.rule.fetch_all");
    case "WebSearch":
      return say("session.rule.search");
    default:
      return arg ? say("session.rule.tool_arg", { tool, arg }) : say("session.rule.tool", { tool });
  }
}

/** Two names of one model: `claude-opus-5-5` and `opus-5.5 · high` are the same choice. */
export const sameModel = (a: string, b: string) =>
  modelName(a.split(" · ")[0] ?? "") === modelName(b.split(" · ")[0] ?? "");

/** The rows of `/model` and of the model pill: the session's own model once, under the name the host lists. */
export const modelChoices = <M extends { name: string }>(rows: M[]): M[] =>
  rows.filter((m, i) => !rows.some((o, j) => j > i && sameModel(o.name, m.name)));

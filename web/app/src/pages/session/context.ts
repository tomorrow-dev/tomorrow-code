import type { CommandEntry } from "../../gen/CommandEntry";
import type { ContextCache } from "../../gen/ContextCache";
import type { HookRow } from "../../gen/HookRow";
import type { MemoryFile } from "../../gen/MemoryFile";
import type { PermissionMode } from "../../gen/PermissionMode";
import type { PermissionRuleRow } from "../../gen/PermissionRuleRow";
import type { RuleBehavior } from "../../gen/RuleBehavior";
import type { SessionSettings } from "../../gen/SessionSettings";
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

/** What `/memory` says of a file beside its path: its scope, and its size or that it is missing. */
export const memoryNote = (f: MemoryFile): string =>
  `${f.scope} · ${f.text == null ? "—" : `${f.text.split("\n").length} l.`}`;

const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1);

/** A model as a person says it: `claude-sonnet-5-5` is « Sonnet 5.5 », `gpt-5.2-codex` « GPT-5.2 Codex ». What
 * follows ` · ` (an effort the host appended) is kept. */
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
  return [nice, ...rest].join(" · ");
}

/** The cost of a session, or nothing when it is zero (« $0.00 » on a subscription says nothing). */
export const spent = (cost: string): string | null =>
  /^\$?\s?0+([.,]0+)?\s?\$?$/.test(cost.trim()) ? null : cost;

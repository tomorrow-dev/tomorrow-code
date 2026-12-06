import type { CommandEntry } from "../../gen/CommandEntry";
import type { ContextCache } from "../../gen/ContextCache";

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

/** The skills of `/skills`: those with a visibility, the most costly first. */
export const skillRows = (commands: CommandEntry[]): CommandEntry[] =>
  commands.filter((c) => c.shown != null).sort((a, b) => (b.tokens ?? 0) - (a.tokens ?? 0));

/** The place of the request in front among those that wait: the one the person moved to, else the oldest. */
export function front(open: readonly { id: string }[], chosen: string | null): number {
  const at = chosen === null ? -1 : open.findIndex((p) => p.id === chosen);
  return at < 0 ? 0 : at;
}

/** The request `by` places away from `at`, round the queue. */
export function step(open: readonly { id: string }[], at: number, by: number): string | null {
  const n = open.length;
  return n === 0 ? null : (open[(((at + by) % n) + n) % n]?.id ?? null);
}

/** A permission rule as the policy reads one: `Tool` or `Tool(content)`, an MCP tool named `mcp__server__tool`. */
export function isRule(text: string): boolean {
  return /^[A-Za-z][\w-]*(\(.+\))?$/.test(text.trim());
}

import type { Backlog } from "../../gen/Backlog";
import { http } from "../../net";

/** The tracked backlog of the projects in scope, or `"error"` when the daemon did not give it. */
export type Loaded = Backlog | "error" | null;

export async function loadBacklog(scope: { p: string }): Promise<Loaded> {
  try {
    const res = await http(`/api/backlog${scope.p ? `?p=${encodeURIComponent(scope.p)}` : ""}`, undefined, {
      background: true,
    });
    return res.ok ? ((await res.json()) as Backlog) : "error";
  } catch {
    return "error";
  }
}

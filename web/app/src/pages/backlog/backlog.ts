import { createSignal } from "solid-js";
import type { Backlog } from "../../gen/Backlog";
import type { BacklogColumn } from "../../gen/BacklogColumn";
import { http } from "../../net";

/** The tracked backlog of the projects in scope, or `"error"` when the daemon did not give it. */
export type Loaded = Backlog | "error" | null;

/** Bumped when the bar changes the backlog: the pages showing it read it again. */
const [backlogStamp, setStamp] = createSignal(0);

export { backlogStamp };
export const bumpBacklog = (): void => {
  setStamp((n) => n + 1);
};

export async function loadBacklog(scope: { p: string; v?: number }): Promise<Loaded> {
  try {
    const res = await http(`/api/backlog${scope.p ? `?p=${encodeURIComponent(scope.p)}` : ""}`, undefined, {
      background: true,
    });
    return res.ok ? ((await res.json()) as Backlog) : "error";
  } catch {
    return "error";
  }
}

/** One page of a column of the board, newest change first; `cursor` is the `next_cursor` of the page before. */
export async function loadColumn(
  project: string,
  status: BacklogColumn,
  cursor: string | null = null,
): Promise<Loaded> {
  const query = new URLSearchParams({ status, limit: "30" });
  if (project) query.set("p", project);
  if (cursor) query.set("cursor", cursor);
  try {
    const res = await http(`/api/backlog?${query}`, undefined, { background: true });
    return res.ok ? ((await res.json()) as Backlog) : "error";
  } catch {
    return "error";
  }
}

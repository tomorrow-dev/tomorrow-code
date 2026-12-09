import { backlogStamp, loadBacklog } from "../pages/backlog/backlog";
import { createResource } from "../resource";
import { project } from "../router";

type Item = { id: string; project: string; title: string };

/** The items of the backlog in scope, for the pages that name a session by its item; `failed` when the daemon did not give them. */
export function useItems(): (() => Item[]) & { failed: () => boolean; retry: () => void } {
  const [backlog, { refetch }] = createResource(() => ({ p: project(), v: backlogStamp() }), loadBacklog, {
    initialValue: null,
  });
  const items = () => {
    const b = backlog();
    return b && b !== "error" ? b.items : [];
  };
  return Object.assign(items, { failed: () => backlog() === "error", retry: () => void refetch() });
}

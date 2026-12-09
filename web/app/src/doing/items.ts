import { backlogStamp, loadBacklog } from "../pages/backlog/backlog";
import { createResource } from "../resource";
import { project } from "../router";

/** The items of the backlog in scope, for the pages that name a session by its item. */
export function useItems(): () => { id: string; project: string; title: string }[] {
  const [backlog] = createResource(() => ({ p: project(), v: backlogStamp() }), loadBacklog, {
    initialValue: null,
  });
  return () => {
    const b = backlog();
    return b && b !== "error" ? b.items : [];
  };
}

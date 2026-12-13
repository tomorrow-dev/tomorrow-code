import { createEffect, createMemo, createRoot } from "solid-js";
import { asksYou, state } from "../data";
import { itemOfTicket } from "../doing/rules";
import type { BacklogItem } from "../gen/BacklogItem";
import type { ProjectGroup } from "../gen/ProjectGroup";
import type { ProjectRegistry } from "../gen/ProjectRegistry";
import type { Session } from "../gen/Session";
import { getJson } from "../net";
import { backlogStamp, loadColumn } from "../pages/backlog/backlog";
import { groupOf as itemGroup } from "../pages/backlog/rows";
import { createResource } from "../resource";
import { project, setProject } from "../router";

const loadRegistry = (): Promise<ProjectRegistry> => getJson("/api/projects");

const derived = createRoot(() => {
  // The registry, read again when the projects of the Vue change or a group is changed.
  // Not on the pairing page: the device has no cookie yet, the daemon would answer 401.
  const [registry, { refetch }] = createResource(
    () => location.pathname !== "/pair" && state.projects.length + 1,
    loadRegistry,
  );
  const currentGroup = createMemo(() => registry()?.groups.find((g) => g.id === project()));
  /** The folders of the projects of the group in scope (the ids of the Vue) and its own folder. */
  const groupPaths = createMemo(() => {
    const group = currentGroup();
    if (!group) return null;
    const ids = new Set(group.projects);
    const paths = (registry()?.projects ?? [])
      .filter((p) => ids.has(p.id))
      .flatMap((p) => p.copies.map((c) => c.path));
    return new Set(group.folder ? [...paths, group.folder] : paths);
  });
  // `?project=` by short name (`demo-api`): replaced by the id of the project once the registry is read.
  createEffect(() => {
    const p = project();
    const reg = registry();
    if (!p || !reg || reg.projects.some((x) => x.id === p || x.copies.some((c) => c.path === p))) return;
    if (reg.groups.some((g) => g.id === p)) return;
    const named = reg.projects.filter((x) => x.name === p);
    const [only] = named;
    if (named.length === 1 && only) setProject(only.id);
  });
  return { registry, refetch, currentGroup, groupPaths };
});

export const registry = derived.registry;
export const refetchRegistry = (): void => void derived.refetch();
export const currentGroup = derived.currentGroup;

/** The project a read of the daemon is narrowed to (`?p=`): none for a group, kept by `inScope` on the page. */
export const scopedProject = (): string => (currentGroup() ? "" : project());

/** The group of the project `id` of the Vue (its folder), if any. */
export const groupOf = (id: string): ProjectGroup | undefined => {
  const reg = registry();
  const p = reg?.projects.find((x) => x.id === id || x.copies.some((c) => c.path === id));
  return p?.group ? reg?.groups.find((g) => g.id === p.group) : undefined;
};

/** Keeps only what belongs to the project or group in scope; all projects when none is selected. */
export const inScope = (p: string | null | undefined): boolean =>
  !project() || p === project() || (!!p && !!derived.groupPaths()?.has(p));

/** What « en cours » means everywhere: the session works, or a task of it runs in the background. */
export const underWay = (s: Session): boolean => s.state === "working" || s.running.length > 0;

/**
 * The work done and proved that waits for the person's validation, in scope, when no question of the inbox already
 * brings it: with the inbox, what « N décisions t'attendent » counts everywhere (home, menu, Work).
 */
const reviews = createRoot(() => {
  const [tested] = createResource(
    () =>
      location.pathname !== "/pair" && state.projects.length > 0 && { p: scopedProject(), v: backlogStamp() },
    async (k: { p: string }): Promise<BacklogItem[]> => {
      const page = await loadColumn(k.p, "test");
      return page && page !== "error" ? page.items : [];
    },
    { initialValue: [] },
  );
  return createMemo(() => {
    const asked = new Set(
      state.decisions.filter(asksYou).map((d) => `${d.project ?? ""}#${itemOfTicket(d.ticket) ?? ""}`),
    );
    return (tested() ?? []).filter(
      (i) => inScope(i.project) && itemGroup(i) === "review" && !asked.has(`${i.project}#${i.id}`),
    );
  });
});

/** The items to validate that no question of the inbox brings, in scope. */
export const toReview = reviews;

const counts = createRoot(() => ({
  currentProject: createMemo(() => state.projects.find((p) => p.id === project())),
  waiting: createMemo(
    () => state.decisions.filter((d) => asksYou(d) && inScope(d.project)).length + reviews().length,
  ),
  working: createMemo(() => state.sessions.filter((s) => underWay(s) && inScope(s.project)).length),
  goals: createMemo(() => state.objectives.filter((o) => o.done < o.total && inScope(o.project)).length),
}));

export const currentProject = counts.currentProject;
export const inScopeCounts = { waiting: counts.waiting, working: counts.working, goals: counts.goals };

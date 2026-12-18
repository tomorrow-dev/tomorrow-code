import { createEffect, createMemo, createRoot } from "solid-js";
import { asksYou, state } from "../data";
import { itemOfTicket } from "../doing/rules";
import type { BacklogItem } from "../gen/BacklogItem";
import type { Decision } from "../gen/Decision";
import type { ProjectGroup } from "../gen/ProjectGroup";
import type { ProjectRegistry } from "../gen/ProjectRegistry";
import type { ProposedSkill } from "../gen/ProposedSkill";
import type { Session } from "../gen/Session";
import { getJson } from "../net";
import { backlogStamp, loadColumn } from "../pages/backlog/backlog";
import { groupOf as itemGroup, stoppedForYou } from "../pages/backlog/rows";
import { createResource } from "../resource";
import { project, setProject } from "../router";
import { hiddenDecision, hiddenItem, reconcile } from "../settling";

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

/**
 * The scope is known: no project chosen, or the registry read and the project of the address no longer a short name
 * about to be replaced by its id. Until then a page that reads by project would show the empty answer of a name.
 */
export const scopeKnown = (): boolean => {
  const p = project();
  if (!p) return true;
  const reg = derived.registry();
  if (!reg) return false;
  const known = reg.projects.some((x) => x.id === p || x.copies.some((c) => c.path === p));
  return known || reg.groups.some((g) => g.id === p) || reg.projects.filter((x) => x.name === p).length !== 1;
};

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
 * The items that wait for the person with no question of the inbox to bring them, in scope: the work done and proved
 * to validate, and the work that stopped (« Bloqué », a merge taken back) for them to relaunch. With the inbox, what
 * « N décisions t'attendent » counts everywhere (home, menu, Work, the bell), as the item's sheet says « À toi ».
 */
const reviewed = createRoot(() => {
  const [tested] = createResource(
    () =>
      location.pathname !== "/pair" && state.projects.length > 0 && { p: scopedProject(), v: backlogStamp() },
    async (k: {
      p: string;
      v: number;
    }): Promise<{ items: BacklogItem[]; skills: ProposedSkill[]; stamp: number }> => {
      // A blocked item stays in the column of the work under way.
      const pages = await Promise.all([loadColumn(k.p, "test"), loadColumn(k.p, "doing")]);
      const read = pages.flatMap((page) => (page && page !== "error" ? [page] : []));
      return { items: read.flatMap((page) => page.items), skills: read[0]?.skills ?? [], stamp: k.v };
    },
    { initialValue: { items: [], skills: [], stamp: -1 } },
  );
  const learned = createMemo(() => (tested()?.skills ?? []).filter((s) => inScope(s.project)));
  const reviews = createMemo(() => {
    const asked = new Set(
      state.decisions.filter(asksYou).map((d) => `${d.project ?? ""}#${itemOfTicket(d.ticket) ?? ""}`),
    );
    return (tested()?.items ?? []).filter(
      (i) =>
        inScope(i.project) &&
        (itemGroup(i) === "review" || stoppedForYou(i)) &&
        !asked.has(`${i.project}#${i.id}`) &&
        !hiddenItem(`${i.project}#${i.id}`),
    );
  });
  createEffect(() =>
    reconcile(new Set(state.decisions.map((d) => d.id)), backlogStamp(), tested()?.stamp ?? -1),
  );
  return { reviews, learned };
});
const reviews = reviewed.reviews;

/** The items to validate or to relaunch that no question of the inbox brings, in scope. */
export const toReview = reviews;

/** The skills the agent proposed at the end of an item, in scope: « Ce que l'agent a appris ». */
export const learned = reviewed.learned;

/** What waits for the person, in scope: the decisions that ask them, then the items to review or relaunch. */
export type Walked = { kind: "decision"; d: Decision } | { kind: "item"; i: BacklogItem };
export type Waiting = Walked | { kind: "skill"; s: ProposedSkill };

const counts = createRoot(() => {
  const waitingForYou = createMemo<Waiting[]>(() => [
    ...state.decisions
      .filter((d) => asksYou(d) && inScope(d.project) && !hiddenDecision(d.id))
      .map((d): Waiting => ({ kind: "decision", d })),
    ...reviews().map((i): Waiting => ({ kind: "item", i })),
    ...learned().map((s): Waiting => ({ kind: "skill", s })),
  ]);
  return {
    waitingForYou,
    currentProject: createMemo(() => state.projects.find((p) => p.id === project())),
    waiting: createMemo(() => waitingForYou().length),
    working: createMemo(() => state.sessions.filter((s) => underWay(s) && inScope(s.project)).length),
    goals: createMemo(() => state.objectives.filter((o) => o.done < o.total && inScope(o.project)).length),
  };
});

/** The single list of what waits for the person; every « À toi » reads it. */
export const waitingForYou = counts.waitingForYou;

export const currentProject = counts.currentProject;
export const inScopeCounts = { waiting: counts.waiting, working: counts.working, goals: counts.goals };

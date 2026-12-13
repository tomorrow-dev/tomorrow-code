import type { Key } from "./i18n";
import type { IconName } from "./shell/icons";

export type PageId =
  | "view"
  | "autonomy"
  | "work"
  | "sessions"
  | "running"
  | "new"
  | "code"
  | "prs"
  | "extensions"
  | "capacity"
  | "journal"
  | "artifacts"
  | "settings";

export interface Page {
  id: PageId;
  path: string;
  label: Key;
  question: Key;
  icon: IconName;
  /** Key of the `g` + letter shortcut. */
  key?: string;
}

const page = (id: PageId, path: string, label: Key, question: Key, icon: IconName, key?: string): Page => ({
  id,
  path,
  label,
  question,
  icon,
  key,
});

/** Always visible: no technical word. */
export const MAIN: Page[] = [
  page("view", "/", "nav.view", "page.view.q", "home", "a"),
  page("work", "/work", "nav.work", "page.work.q", "kanban", "w"),
  page("sessions", "/sessions", "nav.sessions", "page.sessions.q", "chat", "e"),
  page("code", "/code", "nav.code", "page.code.q", "code", "k"),
];

/** The workshop pages, under the folded group « More ». */
export const MORE: Page[] = [
  page("prs", "/pull-requests", "nav.prs", "page.prs.q", "pr", "p"),
  page("artifacts", "/artifacts", "nav.artifacts", "page.artifacts.q", "file", "l"),
  page("autonomy", "/autonomy", "nav.autonomy", "page.autonomy.q", "target", "o"),
];

/** The pages of « More » listed only when they hold something. */
export const WHEN_FILLED: ReadonlySet<PageId> = new Set<PageId>(["prs", "artifacts"]);

/** Pages reached from another one, not from the menu: the journal and the capacity from Home, the extensions from
 * Settings. The palette and their `g` shortcut still open them. */
export const INSIDE: Page[] = [
  page("journal", "/journal", "nav.journal", "page.journal.q", "history", "j"),
  page("capacity", "/capacity", "nav.capacity", "page.capacity.q", "gauge", "c"),
  page("extensions", "/extensions", "nav.extensions", "page.extensions.q", "ext", "x"),
];

export const SETTINGS: Page = page(
  "settings",
  "/settings",
  "nav.settings",
  "page.settings.q",
  "settings",
  "r",
);

/** The sessions at work and their background tasks: a filter of the sessions. */
export const RUNNING: Page = page(
  "running",
  "/sessions?filter=running",
  "nav.running",
  "page.running.q",
  "play",
);

export const NEW_SESSION: Page = page("new", "/new", "nav.new_session", "page.new.q", "plus");

export const ALL_PAGES: Page[] = [...MAIN, RUNNING, ...MORE, ...INSIDE, SETTINGS, NEW_SESSION];

/** The main pages shown in the project in view: Code needs one. */
export const mainPages = (project: string): Page[] => MAIN.filter((p) => p.id !== "code" || project);

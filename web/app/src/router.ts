import { createSignal } from "solid-js";

const STORAGE = "tmrw.project";

/** The French values of the old `?etat=`. */
const OLD_STATES: Record<string, string> = {
  chargement: "loading",
  vide: "empty",
  erreur: "error",
  "hors-ligne": "offline",
  charge: "load",
};

/** Rewrites the old parameters of an address (`?p=`, `?etat=`) into their English names. */
function upgrade(): void {
  const u = new URL(location.href);
  const p = u.searchParams.get("p");
  const etat = u.searchParams.get("etat");
  if (p === null && etat === null) return;
  if (p !== null && !u.searchParams.has("project")) u.searchParams.set("project", p);
  if (etat !== null && !u.searchParams.has("state")) u.searchParams.set("state", OLD_STATES[etat] ?? etat);
  u.searchParams.delete("p");
  u.searchParams.delete("etat");
  history.replaceState(history.state, "", u);
}

const read = () => {
  upgrade();
  return new URL(location.href);
};
const [url, setUrl] = createSignal(read());

// The home opened without a project (the app started, `/` typed) shows them all, and so do the pages after it:
// nothing hides behind a project chosen days ago.
if (url().pathname === "/" && !url().searchParams.has("project")) localStorage.removeItem(STORAGE);

window.addEventListener("popstate", () => setUrl(read()));

export const path = (): string => url().pathname;
export const param = (name: string): string | null => url().searchParams.get(name);

/** Project in scope: `?project=` first, otherwise the last choice. Empty string means all projects. */
export const project = (): string => param("project") ?? localStorage.getItem(STORAGE) ?? "";

export function navigate(to: string, opts: { project?: string | null; replace?: boolean } = {}): void {
  const next = new URL(to, location.href);
  const p = opts.project === undefined ? project() : opts.project;
  if (p) next.searchParams.set("project", p);
  else next.searchParams.delete("project");
  next.searchParams.delete("p");
  if (!next.searchParams.has("state") && param("state"))
    next.searchParams.set("state", param("state") as string);
  localStorage.setItem(STORAGE, p ?? "");
  history[opts.replace ? "replaceState" : "pushState"](null, "", next);
  setUrl(read());
  // A new page opens at its top; a parameter rewritten in place (project, filter) leaves the reader where they are.
  if (!opts.replace) window.scrollTo(0, 0);
}

/** Changes the project in scope without leaving the page. */
export const setProject = (p: string): void =>
  navigate(location.pathname + location.search, { project: p, replace: true });

/** `href` of an internal link that keeps the context. */
export function href(to: string, p: string = project()): string {
  const next = new URL(to, location.origin);
  if (p) next.searchParams.set("project", p);
  const simulated = param("state");
  if (simulated) next.searchParams.set("state", simulated);
  return next.pathname + next.search;
}

/** Intercepts clicks on internal links, so navigation never reloads the page. */
export function interceptLinks(): void {
  document.addEventListener("click", (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = (e.target as Element).closest("a[href]");
    if (!a || a.hasAttribute("target") || a.hasAttribute("download")) return;
    const target = new URL(a.getAttribute("href") as string, location.href);
    if (target.origin !== location.origin) return;
    e.preventDefault();
    navigate(target.pathname + target.search + target.hash, {
      project: target.searchParams.get("project") ?? target.searchParams.get("p") ?? "",
    });
  });
}

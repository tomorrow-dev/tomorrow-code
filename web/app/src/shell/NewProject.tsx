import { createMemo, createSignal, For, Match, onCleanup, onMount, Show, Switch } from "solid-js";
import { refusal, state } from "../data";
import type { Detection } from "../gen/Detection";
import type { Discovery } from "../gen/Discovery";
import type { ProjectRegistry } from "../gen/ProjectRegistry";
import { say, t } from "../i18n";
import { http, inFlight } from "../net";
import { bumpBacklog } from "../pages/backlog/backlog";
import { createResource } from "../resource";
import { navigate } from "../router";
import { setNewProjectOpen, toast } from "../ui";
import { Icon, Logo } from "./Icon";
import { currentGroup } from "./scope";
import "./newProject.css";

type Tab = "new" | "open" | "clone";

/** The kinds of line of the "Detected" box the daemon names (`detect` in `projects/create.rs`). */
const DETECTIONS = [
  "git",
  "github",
  "no_github",
  "no_git",
  "claude_dir",
  "no_claude_dir",
  "claude_md",
  "backlog",
] as const;

const ASCII: Record<string, string> = { æ: "ae", œ: "oe", ß: "ss", ø: "o" };

/**
 * The name of a new project as its folder and its repository take it, the rule of the daemon
 * (`slug` in `projects/create.rs`): accents off, lowercase, anything but `[a-z0-9._-]` a dash,
 * dashes run together and trimmed.
 */
export function slugOf(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/[æœßø]/g, (ch) => ASCII[ch] ?? ch)
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9._-]/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-|-$/g, "");
}
const TABS: Tab[] = ["new", "open", "clone"];

/** The folders of the workspace and the repositories to clone: those of the org of `group` when it has one. */
async function discover([host, group]: [string, string]): Promise<Discovery | null> {
  const linked = group ? `&group=${encodeURIComponent(group)}` : "";
  const res = await http(`/api/discover?host=${encodeURIComponent(host)}${linked}`);
  return res.ok ? ((await res.json()) as Discovery) : null;
}

async function groups(): Promise<ProjectRegistry["groups"]> {
  const res = await http("/api/projects").catch(() => null);
  return res?.ok ? ((await res.json()) as ProjectRegistry).groups : [];
}

/** The three ways to add a project: a new folder in the workspace, an existing folder, a repository to clone. */
export default function NewProject() {
  // The daemon makes a project on its own machine only.
  const online = () => state.hosts.filter((h) => h.online && h.id === "local");
  const [chosen, setHost] = createSignal<string | null>(null);
  // Read again while `state.hosts` fills: the dialog may open before the first snapshot.
  const host = () => chosen() ?? online()[0]?.id ?? "";
  const [failed, setFailed] = createSignal<string | null>(null);
  const [known] = createResource(groups);
  // The group in scope by default: its folder, its org.
  const [group, setGroup] = createSignal(currentGroup()?.id ?? "");
  const linked = () => (known()?.find((g) => g.id === group())?.org ? group() : "");
  const [found] = createResource((): [string, string] => [host(), linked()], discover);
  const [tab, setTab] = createSignal<Tab>("new");
  const [pick, setPick] = createSignal(0);
  const [typed, setName] = createSignal<string | null>(null);
  const [git, setGit] = createSignal(true);
  // In a group linked to an org, the new project gets its private repository there.
  const [github, setGithub] = createSignal(!!currentGroup()?.org);
  const [claudeMd, setClaudeMd] = createSignal(true);
  const [folder, setFolder] = createSignal<string | null>(null);
  // The clone tab opens empty: what is typed names the repository and filters the list.
  const [repo, setRepo] = createSignal("");
  let root!: HTMLDivElement;

  const slug = () => slugOf(name());
  const workspace = () =>
    known()?.find((g) => g.id === group())?.folder ?? found()?.workspace ?? "~/Workspace";
  const owner = () =>
    known()?.find((g) => g.id === group())?.org ??
    state.projects.find((p) => p.repo)?.repo?.split("/")[0] ??
    "";
  const path = () => `${workspace()}/${slug()}`;
  /** The name offered before one is typed, in the language of the page, else the first of `-2`, `-3`… that is free. */
  const freeName = () => {
    const taken = new Set(found()?.taken ?? []);
    const base = t("np.default_name");
    let name = base;
    for (let n = 2; taken.has(`${workspace()}/${name}`); n++) name = `${base}-${n}`;
    return name;
  };
  const name = () => typed() ?? freeName();
  /** Why the name cannot be created, checked as it is typed; the daemon checks it again. */
  const nameProblem = (): "empty" | "dot" | "slash" | "taken" | null => {
    const raw = name().trim();
    if (!raw || !slug()) return "empty";
    if (/[/\\]/.test(raw)) return "slash";
    if (raw.startsWith(".")) return "dot";
    if (found()?.taken.includes(path())) return "taken";
    return null;
  };
  const folders = () => found()?.folders ?? [];
  const repos = () => found()?.repos ?? [];
  const folderValue = () => folder() ?? folders()[pick()]?.path ?? "";
  const repoValue = () => repo().trim();
  const shownRepos = () => {
    const query = repoValue().toLowerCase();
    return repos().filter((r) => r.toLowerCase().includes(query));
  };
  /** A line of the "Detected" box in the language of the page; the daemon's own words otherwise. */
  const detection = (d: Detection) =>
    DETECTIONS.includes(d.key as (typeof DETECTIONS)[number])
      ? t(`np.det.${d.key as (typeof DETECTIONS)[number]}` as const, { arg: d.arg })
      : d.text;
  const close = () => setNewProjectOpen(false);
  const select = (next: Tab) => {
    setTab(next);
    setPick(0);
    setFolder(null);
    setRepo("");
  };

  const [going, go] = inFlight(async () => {
    const g = group() || null;
    const project =
      tab() === "new"
        ? {
            source: "create" as const,
            name: slug(),
            git: git(),
            github: github(),
            claude_md: claudeMd(),
            group: g,
          }
        : tab() === "open"
          ? { source: "open" as const, path: folderValue(), group: g }
          : { source: "clone" as const, repo: repoValue(), group: g };
    setFailed(null);
    const reason = await refusal({ cmd: "add_project", host: host(), project });
    if (reason !== null) return setFailed(reason);
    toast(t(tab() === "clone" ? "np.cloning" : "np.added"), { ms: 3500 });
    // The first launch of the project that was just made, not of another one.
    const made =
      tab() === "new"
        ? path()
        : tab() === "open"
          ? folderValue()
          : `${workspace()}/${repoValue().split("/")[1] ?? repoValue()}`;
    close();
    bumpBacklog();
    navigate("/start", { project: made });
  });

  const keys = (e: KeyboardEvent) => e.key === "Escape" && close();
  onMount(() => {
    document.addEventListener("keydown", keys);
    root.querySelector("input")?.focus();
  });
  onCleanup(() => document.removeEventListener("keydown", keys));

  const goLabel = createMemo(() => t(`np.go_${tab()}` as const));

  return (
    <div class="scrim" ref={root} onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="modal np" role="dialog" aria-label={t("np.title")}>
        <div class="np-h">
          <b>{t("np.title")}</b>
          <button class="btn ghost icon sm" type="button" title={t("np.close")} onClick={close}>
            <Icon name="x" />
          </button>
        </div>
        <div class="seg np-tabs" role="tablist">
          <For each={TABS}>
            {(k) => (
              <button type="button" aria-pressed={tab() === k} onClick={() => select(k)}>
                {t(`np.${k}` as const)}
              </button>
            )}
          </For>
        </div>
        <div class="np-b">
          <Switch>
            <Match when={tab() === "new"}>
              <label for="np-name" class="fld">
                <span>{t("np.name")}</span>
                <input
                  id="np-name"
                  name="np-name"
                  class="input"
                  value={name()}
                  spellcheck={false}
                  onInput={(e) => setName(e.currentTarget.value)}
                />
              </label>
              <p class="np-path mono">{path()}</p>
              <Show when={nameProblem()}>
                {(problem) => (
                  <p class="np-err" role="alert">
                    {t(`np.name_${problem()}` as const)}{" "}
                    <Show when={problem() === "taken"}>
                      <button
                        class="btn sm"
                        type="button"
                        onClick={() => {
                          const existing = path();
                          select("open");
                          setFolder(existing);
                        }}
                      >
                        {t("np.add_existing")}
                      </button>
                    </Show>
                  </p>
                )}
              </Show>
              <label for="np-git" class="np-opt">
                <input
                  id="np-git"
                  name="np-git"
                  type="checkbox"
                  checked={git()}
                  onChange={(e) => setGit(e.currentTarget.checked)}
                />{" "}
                {t("np.init_git")}
              </label>
              <label for="np-github" class="np-opt">
                <input
                  id="np-github"
                  name="np-github"
                  type="checkbox"
                  checked={github()}
                  onChange={(e) => setGithub(e.currentTarget.checked)}
                />{" "}
                {t("np.create_gh")}{" "}
                <span class="muted">
                  {t("np.gh_note", { repo: `${owner() ? `${owner()}/` : ""}${slug()}` })}
                </span>
              </label>
              <label for="np-claude-md" class="np-opt">
                <input
                  id="np-claude-md"
                  name="np-claude-md"
                  type="checkbox"
                  checked={claudeMd()}
                  onChange={(e) => setClaudeMd(e.currentTarget.checked)}
                />{" "}
                {t("np.claude_md")}
              </label>
              <p class="np-hint">{t("np.ws_hint")}</p>
            </Match>
            <Match when={tab() === "open"}>
              <label for="np-folder" class="fld">
                <span>{t("np.folder")}</span>
                <input
                  id="np-folder"
                  name="np-folder"
                  class="input mono"
                  value={folderValue()}
                  spellcheck={false}
                  onInput={(e) => setFolder(e.currentTarget.value)}
                />
              </label>
              <div class="np-list">
                <For each={folders()}>
                  {(f, i) => (
                    <button
                      type="button"
                      class={i() === pick() && folder() === null ? "on" : ""}
                      onClick={() => {
                        setPick(i());
                        setFolder(null);
                      }}
                    >
                      <Icon name="folder" />
                      <span class="mono">{f.path}</span>
                    </button>
                  )}
                </For>
              </div>
              <Show when={folders()[pick()] && folder() === null}>
                <div class="label">{t("np.detected")}</div>
                <ul class="np-det">
                  <For each={folders()[pick()]?.detected}>
                    {(d) => (
                      <li class={d.ok ? "ok" : "muted"}>
                        <Icon name={d.ok ? "check" : "minus"} />
                        {detection(d)}
                      </li>
                    )}
                  </For>
                </ul>
              </Show>
            </Match>
            <Match when={tab() === "clone"}>
              <label for="np-repo" class="fld">
                <span>{t("np.repo")}</span>
                <input
                  id="np-repo"
                  name="np-repo"
                  class="input mono"
                  value={repoValue()}
                  spellcheck={false}
                  onInput={(e) => setRepo(e.currentTarget.value)}
                />
              </label>
              <div class="np-list">
                <For each={shownRepos()}>
                  {(r) => (
                    <button
                      type="button"
                      class={repoValue() === r ? "on" : ""}
                      title={linked() ? t("np.clone_now") : r}
                      onClick={() => {
                        setRepo(r);
                        // A repository of the org of the group is cloned in one click.
                        if (linked()) void go();
                      }}
                    >
                      <Logo name="github" />
                      <span class="mono">{r}</span>
                    </button>
                  )}
                </For>
              </div>
              <p class="np-path mono">
                {workspace()}/{repoValue().split("/")[1] ?? repoValue()}
              </p>
            </Match>
          </Switch>
        </div>
        <Show when={failed()}>
          <p class="np-err" role="alert">
            {say(failed() ?? "")}
          </p>
        </Show>
        <div class="np-f">
          <Show when={online().length > 1}>
            <label for="np-host" class="np-host">
              {t("np.host")}{" "}
              <select
                id="np-host"
                name="np-host"
                value={host()}
                onChange={(e) => setHost(e.currentTarget.value)}
              >
                <For each={online()}>{(h) => <option value={h.id}>{h.name}</option>}</For>
              </select>
            </label>
          </Show>
          <Show when={(known()?.length ?? 0) > 0}>
            <label for="np-group" class="np-host">
              {t("np.group")}{" "}
              <select
                id="np-group"
                name="np-group"
                value={group()}
                onChange={(e) => {
                  setGroup(e.currentTarget.value);
                  setGithub(!!known()?.find((g) => g.id === e.currentTarget.value)?.org);
                  setPick(0);
                  setRepo("");
                }}
              >
                <option value="">{t("np.no_group")}</option>
                <For each={known()}>{(g) => <option value={g.id}>{g.name}</option>}</For>
              </select>
            </label>
          </Show>
          <span class="sp" />
          <button class="btn ghost" type="button" onClick={close}>
            {t("np.cancel")}
          </button>
          <button
            class="btn primary"
            type="button"
            disabled={
              !host() ||
              going() ||
              (tab() === "new" && nameProblem() !== null) ||
              (tab() === "clone" && !repoValue())
            }
            aria-busy={going()}
            onClick={() => void go()}
          >
            {goLabel()}
          </button>
        </div>
      </div>
    </div>
  );
}

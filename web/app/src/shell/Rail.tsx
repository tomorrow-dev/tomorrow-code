import { createEffect, createMemo, createSignal, For, type JSX, Show } from "solid-js";
import { Bell } from "../activity/Activity";
import { send, state } from "../data";
import { projectName } from "../format";
import type { Account } from "../gen/Account";
import type { Discovery } from "../gen/Discovery";
import type { Project } from "../gen/Project";
import type { ProjectGroup } from "../gen/ProjectGroup";
import type { ProjectProposal } from "../gen/ProjectProposal";
import { t } from "../i18n";
import { MAIN, MORE, NEW_SESSION, type Page, type PageId, SETTINGS, WHEN_FILLED } from "../nav";
import { http } from "../net";
import { createResource } from "../resource";
import { href, navigate, path, project } from "../router";
import { ask, phone, setNewProjectOpen, setPaletteOpen, toast } from "../ui";
import { type Act, ActionMenu, MoreButton, useActionMenu } from "../ui/ActionMenu";
import { accountActs } from "../ui/accountActions";
import { defineActions } from "../ui/actions";
import { projectActs } from "../ui/projectActions";
import { ContextMenu } from "./ContextMenu";
import { Icon } from "./Icon";
import { currentGroup, groupOf, inScopeCounts, refetchRegistry, registry, scopedProject } from "./scope";

/** Detail pages light up the entry of their parent (spec 4.2), the pages reached from another one that page. */
const PARENT: Record<string, string> = {
  "/session": "/sessions",
  "/delivery": "/pull-requests",
  "/journal": "/",
  "/capacity": "/",
  "/extensions": "/settings",
};
/** The settings page and its sections light up « Settings ». */
const here = () => (path().startsWith("/settings/") ? "/settings" : (PARENT[path()] ?? path()));
const current = (page: Page) => (here() === page.path ? "page" : undefined);

const [filled, setFilled] = createSignal<ReadonlySet<PageId>>(new Set());
let askedFor: string | null = null;
/** Asks once per scope whether the merge requests and the published pages hold anything: empty, they stay out of
 * « More ». */
export function askFilled(scope: string): void {
  if (askedFor === scope) return;
  askedFor = scope;
  const count = (url: string, of: (body: unknown) => number) =>
    http(url, undefined, { background: true })
      .then(async (res) => (res.ok ? of(await res.json()) : 0))
      .catch(() => 0);
  void Promise.all([
    count(
      `/api/prs${scope ? `?p=${encodeURIComponent(scope)}` : ""}`,
      (b) => (b as { items: unknown[] }).items.length,
    ),
    count("/api/artifacts", (b) => (b as unknown[]).length),
  ]).then(([prs, artifacts]) => {
    if (askedFor !== scope) return;
    setFilled(
      new Set<PageId>([...(prs ? ["prs" as const] : []), ...(artifacts ? ["artifacts" as const] : [])]),
    );
  });
}
/** The pages of « More » to list: the empty ones are left out, unless one is open. */
export const moreShown = (pages: Page[], here: (p: Page) => boolean): Page[] =>
  pages.filter((p) => !WHEN_FILLED.has(p.id) || filled().has(p.id) || here(p));

const MORE_KEY = "tmrw.rail.more";
const SEARCH_KEYS = "Ctrl K";
const NEW_KEY = "C";
const [moreOpen, setMoreOpen] = createSignal(localStorage.getItem(MORE_KEY) === "1");
const toggleMore = () => {
  const next = !moreOpen();
  setMoreOpen(next);
  try {
    localStorage.setItem(MORE_KEY, next ? "1" : "0");
  } catch {}
};

/** The actions of an entry of the rail: open it, here or in a new tab. */
const navActs = defineActions("nav", (url: string): Act[] => [
  { id: "open", label: t("pa.open"), icon: "right", run: () => navigate(url), keys: "Enter" },
  {
    id: "tab",
    label: t("pa.new_tab"),
    icon: "layers",
    run: () => void window.open(url, "_blank", "noopener"),
  },
]);
const navMenu = useActionMenu<string>(navActs);

function Link(props: { page: Page; right?: JSX.Element }) {
  const label = () => t(props.page.label);
  return (
    <a
      href={href(props.page.path)}
      aria-current={current(props.page)}
      title={label()}
      {...navMenu.on(href(props.page.path))}
    >
      <Icon name={props.page.icon} />
      <span class="txt">{label()}</span>
      {props.right}
    </a>
  );
}

/** The repositories of the org of `group` not cloned yet, each cloned in a click on the first host online. */
function OrgRepos(props: { group: ProjectGroup }) {
  const host = () => (state.hosts.find((h) => h.online) ?? state.hosts[0])?.id ?? "";
  const [found, { refetch }] = createResource(
    (): [string, string] => [host(), props.group.id],
    async ([h, g]): Promise<Discovery | null> => {
      const res = await http(
        `/api/discover?host=${encodeURIComponent(h)}&group=${encodeURIComponent(g)}`,
      ).catch(() => null);
      return res?.ok ? ((await res.json()) as Discovery) : null;
    },
  );
  const clone = async (repo: string) => {
    const project = { source: "clone" as const, repo, group: props.group.id };
    if (!(await send({ cmd: "add_project", host: host(), project }))) return;
    toast(t("nav.cloning", { repo }), { ms: 3500 });
    refetch();
  };
  return (
    <Show when={(found()?.repos.length ?? 0) > 0}>
      <div class="nav-grp">{t("nav.org_repos", { org: props.group.org ?? "" })}</div>
      <For each={found()?.repos}>
        {(repo) => (
          <div class="prop" title={repo}>
            <Icon name="folder" />
            <span class="txt mono">{repo.split("/")[1] ?? repo}</span>
            <button type="button" class="btn icon" title={t("nav.clone")} onClick={() => clone(repo)}>
              <Icon name="plus" />
            </button>
          </div>
        )}
      </For>
    </Show>
  );
}

export function Rail() {
  createEffect(() => {
    if (moreOpen()) askFilled(scopedProject());
  });
  const waits = (id: string) =>
    state.sessions.filter((s) => s.project === id && s.state === "waiting").length;

  /** The projects of the Vue under their group; those without one last. */
  const grouped = createMemo((): [ProjectGroup | null, Project[]][] => {
    const out = new Map<string, [ProjectGroup | null, Project[]]>();
    for (const p of state.projects) {
      const group = groupOf(p.id) ?? null;
      const key = group?.id ?? "";
      const entry = out.get(key) ?? [group, []];
      entry[1].push(p);
      out.set(key, entry);
    }
    return [...out.values()].sort(([a], [b]) => (!a ? 1 : !b ? -1 : a.name.localeCompare(b.name)));
  });
  const change = async (command: Parameters<typeof send>[0]) => {
    await send(command);
    refetchRegistry();
  };
  const answer = (proposal: ProjectProposal, accept: boolean) =>
    change({ cmd: "answer_proposal", key: proposal.key, accept });
  /** Sends `command` once the delay to undo is over, like the Inbox. */
  const later = (message: string, command: Parameters<typeof send>[0]) =>
    toast(message, { undo: () => {}, commit: () => void change(command) });
  const rename = async (group: ProjectGroup) => {
    const name = await ask(t("nav.group_rename"), { value: group.name });
    if (name && name !== group.name) void change({ cmd: "rename_group", group: group.id, name });
  };
  const merge = async (group: ProjectGroup) => {
    const others = (registry()?.groups ?? []).filter((g) => g.id !== group.id);
    if (others.length === 0) return;
    const name = await ask(t("nav.group_merge"), {
      choices: others.map((g) => g.name),
    });
    const from = others.find((g) => g.name === name);
    if (from)
      later(t("nav.merged", { from: from.name, into: group.name }), {
        cmd: "merge_groups",
        into: group.id,
        from: from.id,
      });
  };
  const groupActs = defineActions("group", (g: ProjectGroup): Act[] => [
    {
      id: "open",
      label: t("pa.open"),
      icon: "right",
      run: () => navigate("/", { project: g.id }),
      keys: "Enter",
    },
    { id: "rename", label: t("pa.group_rename"), icon: "pencil", run: () => void rename(g) },
    ...((registry()?.groups.length ?? 0) > 1
      ? [{ id: "merge", label: t("nav.merge"), icon: "layers" as const, run: () => void merge(g) }]
      : []),
  ]);
  const groupMenu = useActionMenu<ProjectGroup>(groupActs);
  const projectMenu = useActionMenu<Project>(projectActs);
  const accountMenu = useActionMenu<Account>(accountActs);
  /** Sends the settings of `group` with `patch` applied; an empty field leaves it to the user. */
  const setGroup = (
    group: ProjectGroup,
    patch: Partial<Pick<ProjectGroup, "color" | "budget_cents" | "slots">>,
  ) =>
    change({
      cmd: "set_group",
      group: group.id,
      color: group.color,
      budget_cents: group.budget_cents,
      slots: group.slots,
      ...patch,
    });
  const number = (text: string): number | null => {
    const n = Number(text);
    return text.trim() && Number.isFinite(n) && n > 0 ? n : null;
  };
  const registered = (p: Project) =>
    registry()?.projects.find((x) => x.id === p.id || x.copies.some((c) => c.path === p.path));
  const detach = (p: Project) => {
    const r = registered(p);
    if (r?.group)
      later(t("nav.detached", { name: projectName(p.id) }), {
        cmd: "detach_project",
        group: r.group,
        project: r.id,
      });
  };
  const archive = (p: Project) => {
    const r = registered(p);
    if (r)
      later(t("nav.archived", { name: projectName(p.id) }), {
        cmd: "archive_project",
        project: r.id,
        archived: true,
      });
  };
  const projectRow = (p: Project) => (
    <div class="proj-row" {...projectMenu.on(p)}>
      <a class="proj" href={href("/", p.id)} title={p.id} classList={{ on: project() === p.id }}>
        <span class={`pdot p${p.color}`} />
        <span class="txt">{projectName(p.id)}</span>
        <Show when={waits(p.id) > 0}>
          <span class="pa" title={t("ctx.waiting_n", { n: waits(p.id) })} />
        </Show>
      </a>
      <span class="row-acts">
        <Show when={registered(p)?.group}>
          <button type="button" class="btn icon" title={t("nav.detach")} onClick={() => detach(p)}>
            <Icon name="minus" />
          </button>
        </Show>
        <button type="button" class="btn icon" title={t("nav.archive")} onClick={() => archive(p)}>
          <Icon name="archive" />
        </button>
        <MoreButton onOpen={(el) => projectMenu.openAt(p, el)} />
      </span>
    </div>
  );

  return (
    <nav class="rail" aria-label={t("nav.main_aria")}>
      <div class="rail-top">
        {/* On a phone the top bar holds them: one project menu and one bell on the page. */}
        <Show when={!phone()}>
          <ContextMenu />
          <Bell />
        </Show>
      </div>
      <div class="nav">
        <button
          class="nav-i"
          type="button"
          title={t("nav.palette_title")}
          onClick={() => setPaletteOpen(true)}
        >
          <Icon name="search" />
          <span class="txt">{t("nav.search")}</span>
          <kbd>{SEARCH_KEYS}</kbd>
        </button>
        <a
          href={href(NEW_SESSION.path)}
          aria-current={current(NEW_SESSION)}
          title={`${t("nav.new_session")} (${NEW_KEY})`}
        >
          <Icon name="plus" />
          <span class="txt">{t("nav.new_session")}</span>
          <kbd>{NEW_KEY}</kbd>
        </a>
        <div class="nav-gap" />
        <Link page={MAIN[0] as Page} right={<span class="count">{inScopeCounts.waiting() || ""}</span>} />
        <Link page={MAIN[1] as Page} />
        <Link
          page={MAIN[2] as Page}
          right={
            <Show when={inScopeCounts.working() > 0}>
              <span class="meta">{t("nav.running_n", { n: inScopeCounts.working() })}</span>
            </Show>
          }
        />
        <Show when={project()}>
          <Link page={MAIN[3] as Page} />
        </Show>
        <button class="nav-i nav-more" type="button" aria-expanded={moreOpen()} onClick={toggleMore}>
          <Icon name={moreOpen() ? "down" : "right"} />
          <span class="txt">{t("nav.more")}</span>
        </button>
        <For each={moreShown(MORE, (p) => !!current(p))}>
          {(p) => (
            <Show when={moreOpen() || current(p)}>
              <Link page={p} />
            </Show>
          )}
        </For>
        <Show when={currentGroup()}>
          {(g) => (
            <div class="grp-set">
              <div class="nav-grp">{t("nav.group_settings")}</div>
              <GroupNext group={g().id} />
              <div class="grp-colors" role="radiogroup" aria-label={t("nav.group_color")}>
                <For each={[1, 2, 3]}>
                  {(c) => (
                    <button
                      type="button"
                      role="radio"
                      aria-checked={g().color === c}
                      class={`pdot p${c}`}
                      title={t("nav.group_color")}
                      onClick={() => setGroup(g(), { color: g().color === c ? null : c })}
                    />
                  )}
                </For>
              </div>
              <label>
                {t("nav.group_budget")}
                <input
                  name="budget"
                  type="number"
                  min="0"
                  step="0.5"
                  value={(g().budget_cents ?? 0) / 100 || ""}
                  onChange={(e) => {
                    const usd = number(e.currentTarget.value);
                    void setGroup(g(), {
                      budget_cents: usd === null ? null : Math.round(usd * 100),
                    });
                  }}
                />
              </label>
              <label>
                {t("nav.group_slots")}
                <input
                  name="slots"
                  type="number"
                  min="1"
                  step="1"
                  value={g().slots ?? ""}
                  onChange={(e) => {
                    const n = number(e.currentTarget.value);
                    void setGroup(g(), {
                      slots: n === null ? null : Math.round(n),
                    });
                  }}
                />
              </label>
              <Show when={g().org}>
                <OrgRepos group={g()} />
              </Show>
            </div>
          )}
        </Show>
        <Show when={state.projects.length > 0}>
          <div class="nav-grp">{t("nav.projects")}</div>
        </Show>
        <For each={grouped()}>
          {([group, projects]) => (
            <>
              <Show when={group}>
                {(g) => (
                  <div class="nav-sub proj-row" {...groupMenu.on(g())}>
                    <a href={href("/", g().id)} title={g().folder ?? g().org ?? g().name}>
                      <span class={`pdot p${g().color ?? 0}`} />
                      {g().name}
                    </a>
                    <span class="row-acts">
                      <button
                        type="button"
                        class="btn icon"
                        title={t("nav.rename")}
                        onClick={() => rename(g())}
                      >
                        <Icon name="pencil" />
                      </button>
                      <Show when={(registry()?.groups.length ?? 0) > 1}>
                        <button
                          type="button"
                          class="btn icon"
                          title={t("nav.merge")}
                          onClick={() => merge(g())}
                        >
                          <Icon name="layers" />
                        </button>
                      </Show>
                      <MoreButton onOpen={(el) => groupMenu.openAt(g(), el)} />
                    </span>
                  </div>
                )}
              </Show>
              <For each={projects}>{(p) => projectRow(p)}</For>
            </>
          )}
        </For>
        <Show when={(registry()?.proposals.length ?? 0) > 0}>
          <Show when={(registry()?.proposals.length ?? 0) > 1}>
            <div class="nav-grp">{t("nav.proposals")}</div>
          </Show>
          <For each={registry()?.proposals}>
            {(proposal) => (
              <div class="prop" title={proposal.members.join("\n") || (proposal.folder ?? "")}>
                <Icon name={proposal.group ? "layers" : "folder"} />
                <span class="txt">
                  {proposal.group
                    ? t("nav.proposal_group", {
                        name: proposal.name,
                        n: proposal.members.length,
                      })
                    : proposal.name}
                </span>
                <button
                  type="button"
                  class="btn icon"
                  title={t("nav.accept")}
                  onClick={() => answer(proposal, true)}
                >
                  <Icon name="check" />
                </button>
                <button
                  type="button"
                  class="btn icon"
                  title={t("nav.refuse")}
                  onClick={() => answer(proposal, false)}
                >
                  <Icon name="x" />
                </button>
              </div>
            )}
          </For>
        </Show>
        <a
          class="add"
          href="#new-project"
          title={t("nav.new_project")}
          onClick={(e) => {
            e.preventDefault();
            setNewProjectOpen(true);
          }}
        >
          <Icon name="plus" />
          <span class="txt">{t("nav.new_project")}</span>
        </a>
      </div>
      <div class="rail-foot">
        <For each={state.accounts.slice(0, 1)}>
          {(a) => (
            <div class="proj-row" {...accountMenu.on(a)}>
              <a class="proj" href={href("/settings/accounts")} title={`${a.name} · ${a.provider}`}>
                <Icon name="user" />
                <span class="txt">{a.name}</span>
                <Show when={state.accounts.length > 1}>
                  <span class="meta">+{state.accounts.length - 1}</span>
                </Show>
              </a>
              <span class="row-acts">
                <MoreButton onOpen={(el) => accountMenu.openAt(a, el)} />
              </span>
            </div>
          )}
        </For>
        <Link page={SETTINGS} />
      </div>
      <Show when={accountMenu.menu()}>
        {(m) => <ActionMenu at={m()} acts={accountActs(m().of)} close={accountMenu.close} />}
      </Show>
      <Show when={projectMenu.menu()}>
        {(m) => <ActionMenu at={m()} acts={projectActs(m().of)} close={projectMenu.close} />}
      </Show>
      <Show when={groupMenu.menu()}>
        {(m) => <ActionMenu at={m()} acts={groupActs(m().of)} close={groupMenu.close} />}
      </Show>
      <Show when={navMenu.menu()}>
        {(m) => <ActionMenu at={m()} acts={navActs(m().of)} close={navMenu.close} />}
      </Show>
    </nav>
  );
}

/** « Suivant » of a group: the next independent item among the backlogs of its projects, now. */
function GroupNext(props: { group: string }) {
  return (
    <button
      class="pill-b"
      type="button"
      title={t("view.next_group_title")}
      onClick={() => {
        void send({ cmd: "pilot_next_group", group: props.group });
        toast(t("view.next_sent"));
      }}
    >
      <span class="lbl">{t("view.next")}</span>
    </button>
  );
}

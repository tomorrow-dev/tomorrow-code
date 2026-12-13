import { createSignal, For, Show } from "solid-js";
import { act } from "../../activity/store";
import { asksYou, loadState, refusalQuiet, state } from "../../data";
import { projectName } from "../../format";
import type { Project } from "../../gen/Project";
import { t } from "../../i18n";
import { href, navigate } from "../../router";
import { Icon } from "../../shell/Icon";
import { dismissable, setNewProjectOpen } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { ErrorCard } from "../../ui/ErrorCard";
import { Skeleton } from "../../ui/Skeleton";
import { SetRow } from "./Fields";
import "./settings.css";

/** A working copy of a session (`.claude/worktrees`, `.tmrw/worktrees`) belongs to its project, never listed apart. */
const isCopy = (p: Project) => /\/\.(claude|tmrw)\/worktrees\//.test(p.path);

const archive = (id: string) =>
  void act({
    label: t("prj.archived", { name: projectName(id) }),
    target: `project:${id}`,
    run: () => refusalQuiet({ cmd: "archive_project", project: id, archived: true }),
    undo: () => refusalQuiet({ cmd: "archive_project", project: id, archived: false }),
  });

const setSandbox = (id: string, off: boolean) =>
  void act({
    label: t(off ? "prj.sandbox_offed" : "prj.sandbox_oned", {
      name: projectName(id),
    }),
    target: `project:${id}:sandbox`,
    run: () => refusalQuiet({ cmd: "set_project_sandbox", project: id, off }),
    undo: () => refusalQuiet({ cmd: "set_project_sandbox", project: id, off: !off }),
  });

/** The actions of a project's menu (ADR 0024): open it first, archiving last. */
const actionsOf = (p: Project): Act[] => [
  {
    id: "open",
    label: t("set.open"),
    run: () => navigate("/", { project: p.id }),
  },
  {
    id: "sandbox",
    label: t(p.sandbox_off ? "prj.sandbox_on" : "prj.sandbox_off"),
    run: () => setSandbox(p.id, !p.sandbox_off),
  },
  {
    id: "archive",
    label: t("prj.archive"),
    run: () => archive(p.id),
    danger: true,
  },
];

/** The « … » of a project: what is rarely done to it. */
function Menu(props: { id: string; sandboxOff: boolean }) {
  const [open, setOpen] = createSignal(false);
  let root: HTMLDivElement | undefined;
  dismissable(
    () => root,
    open,
    () => setOpen(false),
  );
  return (
    <div class="prj-menu" ref={root}>
      <button
        class="btn sm ghost"
        type="button"
        aria-haspopup="menu"
        aria-expanded={open()}
        aria-label={t("prj.menu", { name: projectName(props.id) })}
        onClick={() => setOpen(!open())}
      >
        <Icon name="more" />
      </button>
      <Show when={open()}>
        <div class="ui-sel-m" role="menu">
          <button
            class="ui-sel-o"
            type="button"
            role="menuitem"
            title={t("prj.sandbox_h")}
            onClick={() => {
              setOpen(false);
              setSandbox(props.id, !props.sandboxOff);
            }}
          >
            <Icon name="shield" />
            <span>{t(props.sandboxOff ? "prj.sandbox_on" : "prj.sandbox_off")}</span>
          </button>
          <button
            class="ui-sel-o"
            type="button"
            role="menuitem"
            onClick={() => {
              setOpen(false);
              archive(props.id);
            }}
          >
            <Icon name="archive" />
            <span>{t("prj.archive")}</span>
          </button>
        </div>
      </Show>
    </div>
  );
}

/** The projects, where they live and what waits in them; the computers themselves are in System. */
export function ProjectsSection() {
  const hostName = (id: string) => state.hosts.find((h) => h.id === id)?.name ?? id;
  const online = (id: string) => state.hosts.find((h) => h.id === id)?.online ?? true;
  const questions = (project: string) =>
    state.decisions.filter((d) => asksYou(d) && d.project === project).length;
  const projects = () => state.projects.filter((p) => !isCopy(p));
  const menu = useActionMenu<Project>();
  return (
    <div class="pg-prj">
      <Show when={loadState() === "error"}>
        <ErrorCard what={t("prj.what")} retry={() => location.reload()} />
      </Show>
      <Show
        when={loadState() !== "loading"}
        fallback={
          <div aria-busy="true">
            <For each={[0, 1, 2]}>{() => <Skeleton height="48px" />}</For>
          </div>
        }
      >
        <SetRow title={t("prj.new")} hint={t("prj.none_h")}>
          <button class="btn sm" type="button" onClick={() => setNewProjectOpen(true)}>
            {t("prj.new")}
          </button>
        </SetRow>
        <For each={projects()}>
          {(p) => (
            <div style={{ display: "contents" }} {...menu.on(p)}>
              <SetRow
                class="prj-row"
                title={projectName(p.id)}
                hint={`${hostName(p.host)} · ${online(p.host) ? t("prj.online") : t("prj.offline")}`}
                words={p.path}
              >
                <Show when={questions(p.id) > 0}>
                  <a class="prj-q" href={href("/", p.id)}>
                    {t("prj.questions", { n: questions(p.id) })}
                  </a>
                </Show>
                <a class="btn sm ghost" href={href("/", p.id)}>
                  {t("set.open")}
                </a>
                <Menu id={p.id} sandboxOff={p.sandbox_off} />
              </SetRow>
            </div>
          )}
        </For>
        <SetRow title={t("prj.computers")} hint={t("prj.computers_h")}>
          <a class="btn sm" href={href("/settings/system")}>
            {t("set.open")}
          </a>
        </SetRow>
      </Show>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={actionsOf(m().of)} close={menu.close} />}
      </Show>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={actionsOf(m().of)} close={menu.close} />}
      </Show>
    </div>
  );
}

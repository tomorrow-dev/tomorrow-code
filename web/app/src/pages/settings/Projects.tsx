import { For, Show } from "solid-js";
import { asksYou, loadState, state } from "../../data";
import { projectName } from "../../format";
import type { Project } from "../../gen/Project";
import { t } from "../../i18n";
import { href } from "../../router";
import { setNewProjectOpen } from "../../ui";
import { ActionMenu, MoreButton, useActionMenu } from "../../ui/ActionMenu";
import { ErrorCard } from "../../ui/ErrorCard";
import { projectActs } from "../../ui/projectActions";
import { Skeleton } from "../../ui/Skeleton";
import { SetRow } from "./Fields";
import "./settings.css";

/** A working copy of a session (`.claude/worktrees`, `.tmrw/worktrees`) belongs to its project, never listed apart. */
const isCopy = (p: Project) => /\/\.(claude|tmrw)\/worktrees\//.test(p.path);

/** The projects, where they live and what waits in them; the computers themselves are in System. */
export function ProjectsSection() {
  const hostName = (id: string) => state.hosts.find((h) => h.id === id)?.name ?? id;
  const online = (id: string) => state.hosts.find((h) => h.id === id)?.online ?? true;
  const questions = (project: string) =>
    state.decisions.filter((d) => asksYou(d) && d.project === project).length;
  const projects = () => state.projects.filter((p) => !isCopy(p));
  const menu = useActionMenu<Project>(projectActs);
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
                <MoreButton onOpen={(el) => menu.openAt(p, el)} />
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
        {(m) => <ActionMenu at={m()} acts={projectActs(m().of)} close={menu.close} />}
      </Show>
    </div>
  );
}

import { act } from "../activity/store";
import { refusalQuiet } from "../data";
import { projectName } from "../format";
import type { Project } from "../gen/Project";
import { t } from "../i18n";
import { href, navigate } from "../router";
import { refetchRegistry, registry } from "../shell/scope";
import { toast } from "../ui";
import type { Act } from "./ActionMenu";
import { defineActions } from "./actions";

const archive = (id: string) =>
  void act({
    label: t("pa.archived", { name: projectName(id) }),
    target: `project:${id}`,
    run: () => refusalQuiet({ cmd: "archive_project", project: id, archived: true }),
    undo: () => refusalQuiet({ cmd: "archive_project", project: id, archived: false }),
  });

const setSandbox = (id: string, off: boolean) =>
  void act({
    label: t(off ? "pa.sandbox_offed" : "pa.sandbox_oned", { name: projectName(id) }),
    target: `project:${id}:sandbox`,
    run: () => refusalQuiet({ cmd: "set_project_sandbox", project: id, off }),
    undo: () => refusalQuiet({ cmd: "set_project_sandbox", project: id, off: !off }),
  });

const registered = (p: Project) =>
  registry()?.projects.find((x) => x.id === p.id || x.copies.some((c) => c.path === p.path));

/**
 * The actions of a project (ADR 0024), the same in the rail and in the settings: open it, its work and its sessions,
 * copy its folder, then the sandbox, taking it out of its group, archiving last.
 */
export const projectActs = defineActions("project", (p: Project): Act[] => {
  const out: Act[] = [
    {
      id: "open",
      label: t("pa.open"),
      icon: "home",
      run: () => navigate("/", { project: p.id }),
      keys: "Enter",
    },
    {
      id: "work",
      label: t("pa.work"),
      icon: "kanban",
      run: () => navigate("/work", { project: p.id }),
      href: href("/work", p.id),
    },
    {
      id: "sessions",
      label: t("pa.sessions"),
      icon: "chat",
      run: () => navigate("/sessions", { project: p.id }),
      href: href("/sessions", p.id),
    },
    {
      id: "copy",
      label: t("pa.copy_path"),
      icon: "clip",
      run: () => void navigator.clipboard?.writeText(p.path).then(() => toast(t("act.copied"))),
    },
    {
      id: "sandbox",
      label: t(p.sandbox_off ? "pa.sandbox_on" : "pa.sandbox_off"),
      icon: "shield",
      run: () => setSandbox(p.id, !p.sandbox_off),
    },
  ];
  const r = registered(p);
  const group = r?.group;
  if (r && group)
    out.push({
      id: "detach",
      label: t("nav.detach"),
      icon: "minus",
      run: () =>
        void refusalQuiet({ cmd: "detach_project", group, project: r.id }).then(() => refetchRegistry()),
    });
  out.push({
    id: "archive",
    label: t("pa.archive"),
    icon: "archive",
    run: () => archive(p.id),
    danger: true,
  });
  return out;
});

// First launch and new project, for development: fixed findings.
import type { Discovery } from "../src/gen/Discovery.ts";
import type { NewProject } from "../src/gen/NewProject.ts";
import type { Project } from "../src/gen/Project.ts";
import type { Welcome } from "../src/gen/Welcome.ts";

export const WELCOME: Welcome = {
  account: { name: "perso", plan: "Max 20×", path: "~/.claude" },
  habits: { skills: 12, agents: 6, mcp: 4, claude_md: true, rules: true },
  found: ["tomorrow-code", "sycode-v1", "lowpoly-engine"],
};

export const DISCOVERY: Discovery = {
  workspace: "~/Workspace",
  folders: [
    {
      path: "~/Workspace/sycode-site",
      detected: [
        { ok: true, text: "git · branche main", key: "git", arg: "main" },
        { ok: true, text: "GitHub : sycatle/sycode-site", key: "github", arg: "sycatle/sycode-site" },
        { ok: true, text: ".claude/ : 2 skills, 1 agent", key: "claude_dir", arg: "" },
        { ok: true, text: "CLAUDE.md", key: "claude_md", arg: "" },
        { ok: true, text: "4 milestones GitHub → objectifs", key: "milestones", arg: "" },
      ],
    },
    {
      path: "~/Workspace/notes-cli",
      detected: [
        { ok: true, text: "git · branche dev", key: "git", arg: "dev" },
        { ok: false, text: "pas de dépôt GitHub", key: "no_github", arg: "" },
        { ok: true, text: "docs/backlog.md → 2 objectifs", key: "backlog", arg: "docs/backlog.md" },
        { ok: false, text: "pas de .claude/", key: "no_claude_dir", arg: "" },
      ],
    },
    {
      path: "~/Downloads/proto-3d",
      detected: [
        { ok: false, text: "pas de git : tmrw peut l'initialiser", key: "no_git", arg: "" },
        { ok: false, text: "aucun ticket trouvé", key: "tickets", arg: "" },
      ],
    },
  ],
  repos: ["sycatle/sycode-site", "sycatle/dotfiles", "lowpoly-labs/tools", "lowpoly-labs/studio"],
  taken: ["~/Workspace/sycode-site", "~/Workspace/notes-cli", "~/Workspace/mon-projet"],
};

/** The project a dev command adds: its name comes from the folder, the repository or the typed name. */
export function projectFrom(host: string, source: NewProject, existing: Project[]): Project {
  const name =
    source.source === "create"
      ? source.name
      : source.source === "open"
        ? (source.path.split("/").pop() ?? "projet")
        : (source.repo.split("/")[1] ?? "projet");
  return {
    id: name,
    host,
    path: source.source === "open" ? source.path : `~/Workspace/${name}`,
    github: source.source === "clone" || (source.source === "create" && source.github),
    color: existing.length % 3,
    branch: "main",
    mode: null,
    pilot: "always",
    autonomy: "balanced",
    guard: "fast",
    sandbox_off: false,
    level: "validate_deliveries",
    ticket_source: "none",
    repo: source.source === "clone" ? source.repo : null,
    synced_at: null,
    backlog_file: null,
    slots: 3,
    tickets: 0,
    pull_requests: 0,
    extensions: 0,
    ahead: 0,
  };
}

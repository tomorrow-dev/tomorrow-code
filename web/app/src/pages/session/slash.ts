import type { Autocompact } from "../../gen/Autocompact";
import type { CoreCommand } from "../../gen/CoreCommand";
import type { Effort } from "../../gen/Effort";

const EFFORTS: Effort[] = ["low", "medium", "high", "xhigh", "max"];

/** A sheet of the session page a slash command opens. */
export type Sheet =
  | "model"
  | "skills"
  | "mcp"
  | "accounts"
  | "sandbox"
  | "permissions"
  | "hooks"
  | "memory"
  | "context";

/** Session commands that open their sheet when typed bare; with arguments they go as text. */
const SHEET_COMMANDS: Sheet[] = ["sandbox", "permissions", "hooks", "memory"];

/** What a slash command of the input becomes: a command of the core, or a line to show. */
export type SlashResult =
  | { fresh: true }
  | { find: string }
  | { branch: string; turns?: number }
  | { rename: string }
  | { command: CoreCommand; open?: boolean; sheet?: Sheet }
  | { sheet: Sheet }
  | { panel: true }
  | { config: true }
  | { exit: true }
  | { go: string }
  | { copy: number }
  | { export: true }
  | { undoAll: true }
  | { theme: true }
  | { keys: true }
  | { ticket: string }
  | { stop: true }
  | { prompt: string }
  | { say: string }
  | null;

/** « Passer en Autopilot » (ADR 0023), the same words as the TUI's `/autopilot session`. */
const AUTOPILOT_HANDOFF =
  "Hand this session over to the Autopilot (ADR 0023). " +
  "1. Sum up what remains to do as one milestone and its tickets, shown as a numbered list; create nothing yet. " +
  "2. Wait: the person removes or renames items, then says « Lancer l'Autopilot ». Nothing starts without it. " +
  "3. Then: commit the unfinished work of this session on a branch, add it as the ticket « Finir : <what> », first in line; " +
  "add the milestone and the other tickets to the backlog (Idées/À cadrer), and turn the Autopilot on (level autopilot). " +
  "4. From then on this session is the pilot's post: ticket status, adding tickets, pause, answers to « À toi » questions. " +
  "Do not modify the code any more, so as not to conflict with the agents.";

export const SLASH_COMMANDS = [
  "compact",
  "autocompact",
  "context",
  "full",
  "pin",
  "insights",
  "skill-shown",
  "chrome",
  "cost",
  "status",
  "help",
  "effort",
  "model",
  "skills",
  "mcp",
  "login",
  "logout",
  "fast",
  "resume",
  "branch",
  "fork",
  "rename",
  "name",
  "undo",
  "diff",
  "clear",
  "reset",
  "new",
  "config",
  "exit",
  "quit",
  "btw",
  "subtask",
  "goal",
  "recap",
  "redo",
  "undo-all",
  "tasks",
  "bashes",
  "team",
  "agents",
  "list-agents",
  "peers",
  "export",
  "copy",
  "theme",
  "keybindings",
  "keymap",
  "stats",
  "cockpit",
  "t",
  "stop",
  "settings",
  "debug-config",
  "experimental",
  "autopilot",
  "update",
  "release-notes",
  "restart",
] as const;

/** Session commands the host reads in a prompt: they go as text, not as a command of the web. */
export const SESSION_COMMANDS = [
  "init",
  "debug",
  "cd",
  "pwd",
  "permissions",
  "sandbox",
  "hooks",
  "memory",
  "plugin",
  "reload-skills",
  "skill-doctor",
] as const;

/** Other names of a command: the `/` menu lists them only once they are typed, under the description of the command. */
export const ALIASES: Record<string, string> = {
  reset: "clear",
  new: "clear",
  quit: "exit",
  name: "rename",
  fork: "branch",
  keymap: "keybindings",
  bashes: "tasks",
  settings: "config",
  "debug-config": "config",
  experimental: "config",
  peers: "list-agents",
};

/** The commands of the `/` menu, each with the key of its description: those of the web, then those the host
 * reads; aliases only when what is typed matches them. */
export function menuCommands(typed: string): { name: string; note: string }[] {
  return [...SLASH_COMMANDS, "usage", ...SESSION_COMMANDS]
    .filter((name) => name.startsWith(typed) && (typed !== "" || !(name in ALIASES)))
    .map((name) => ({ name, note: `session.cmd.${ALIASES[name] ?? name}` }));
}

function autocompact(arg: string): Autocompact | null {
  if (arg === "on" || arg === "off") return arg;
  const n = Number(arg);
  return Number.isFinite(n) && arg !== "" ? { quality: n } : null;
}

/** Parses `/name args`; `null` when the text is not one of the commands the web carries. */
export function parseSlash(text: string, say: { cost: string; help: string; usage: string }): SlashResult {
  if (/^(exit|quit)$/.test(text.trim())) return { exit: true };
  const m = /^\/([a-z-]+)\s*([\s\S]*)$/.exec(text.trim());
  const name = m?.[1] ?? "";
  if (m && !m[2]?.trim() && (SHEET_COMMANDS as string[]).includes(name)) return { sheet: name as Sheet };
  if (!m || !(SLASH_COMMANDS as readonly string[]).includes(name)) return null;
  const arg = (m[2] ?? "").trim();
  switch (name) {
    case "compact":
      return { command: { type: "compact", instructions: arg || null } };
    case "autocompact": {
      const setting = autocompact(arg);
      return setting ? { command: { type: "autocompact", setting } } : { say: say.usage };
    }
    case "context":
      return { sheet: "context" };
    case "full":
      return { command: { type: "full" } };
    case "pin":
      return arg ? { command: { type: "pin", text: arg } } : { say: say.usage };
    case "skill-shown": {
      const [skill, shown] = arg.split(/\s+/);
      const values = ["on", "name_only", "user_invocable_only", "off"] as const;
      const value = values.find((v) => v === shown?.replaceAll("-", "_"));
      return skill && value
        ? { command: { type: "skill_shown", name: skill, shown: value } }
        : { say: say.usage };
    }
    case "insights": {
      const days = Number(arg);
      return { command: { type: "insights", days: Number.isInteger(days) && days > 0 ? days : 30 } };
    }
    case "chrome":
      return ["", "status", "enable", "disable", "reconnect"].includes(arg)
        ? { prompt: `/chrome ${arg}`.trim() }
        : { say: say.usage };
    case "effort":
      if (arg === "auto") return { command: { type: "auto_effort" } };
      return EFFORTS.includes(arg as Effort)
        ? { command: { type: "effort", effort: arg as Effort } }
        : { say: say.usage };
    case "model":
      return { sheet: "model" };
    case "mcp":
      return { sheet: "mcp" };
    case "login":
    case "logout":
      return { sheet: "accounts" };
    case "skills":
      return { sheet: "skills" };
    case "fast":
      return { command: { type: "fast", on: arg !== "off" } };
    case "resume":
      return arg ? { find: arg } : { command: { type: "resume" } };
    case "branch":
    case "fork": {
      const at = /^--turns\s+(\d+)\s*([\s\S]*)$/.exec(arg);
      return at ? { branch: (at[2] ?? "").trim(), turns: Number(at[1]) } : { branch: arg };
    }
    case "rename":
    case "name":
      return arg ? { rename: arg } : { say: say.usage };
    case "undo":
      return { command: { type: "undo" } };
    case "diff":
      return { command: { type: "diff", scope: arg === "turn" || arg === "last" ? "last_turn" : "session" } };
    case "clear":
    case "reset":
    case "new":
      return { fresh: true };
    case "cost":
      return { say: say.cost };
    case "status":
      return { panel: true };
    case "config":
    case "settings":
    case "debug-config":
    case "experimental":
      return { config: true };
    case "autopilot":
      return arg === "session" ? { prompt: AUTOPILOT_HANDOFF } : { config: true };
    case "btw":
      return arg ? { command: { type: "aside", question: arg } } : { say: say.usage };
    case "subtask":
      return arg ? { command: { type: "subtask", task: arg } } : { say: say.usage };
    case "goal":
      if (arg === "clear") return { command: { type: "clear_goal" } };
      return arg ? { command: { type: "set_goal", condition: arg } } : { say: say.usage };
    case "recap":
      return { command: { type: "recap" } };
    case "redo":
      return { command: { type: "redo" } };
    case "undo-all":
      return { undoAll: true };
    case "tasks":
    case "bashes":
    case "team":
      return { panel: true };
    case "agents":
      return { go: "/extensions" };
    case "list-agents":
    case "peers":
      return { go: "/running" };
    case "stats":
      return { go: "/capacity" };
    case "cockpit":
      return { go: "/" };
    case "update":
    case "release-notes":
    case "restart":
      return { go: "/settings/system" };
    case "export":
      return { export: true };
    case "copy": {
      const n = arg ? Number(arg) : 1;
      return Number.isInteger(n) && n > 0 ? { copy: n } : { say: say.usage };
    }
    case "theme":
      return { theme: true };
    case "keybindings":
    case "keymap":
      return { keys: true };
    case "t":
      return arg ? { ticket: arg } : { say: say.usage };
    case "stop":
      return { stop: true };
    case "exit":
    case "quit":
      return { exit: true };
    default:
      return { say: say.help };
  }
}

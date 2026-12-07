import type { Autocompact } from "../../gen/Autocompact";
import type { CoreCommand } from "../../gen/CoreCommand";
import type { Effort } from "../../gen/Effort";

const EFFORTS: Effort[] = ["low", "medium", "high", "xhigh", "max"];

/** A sheet of the session page a slash command opens. */
export type Sheet = "model" | "skills" | "mcp" | "accounts" | "sandbox" | "permissions" | "hooks" | "memory";

/** Session commands that open their sheet when typed bare; with arguments they go as text. */
const SHEET_COMMANDS: Sheet[] = ["sandbox", "permissions", "hooks", "memory"];

/** What a slash command of the input becomes: a command of the core, or a line to show. */
export type SlashResult =
  | { fresh: true }
  | { find: string }
  | { branch: string }
  | { rename: string }
  | { command: CoreCommand; diff?: boolean; open?: boolean; sheet?: Sheet }
  | { sheet: Sheet }
  | { panel: true }
  | { config: true }
  | { exit: true }
  | { prompt: string }
  | { say: string }
  | null;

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
] as const;

/** What the menu says of each session command. */
export const SESSION_NOTES: Record<(typeof SESSION_COMMANDS)[number], string> = {
  init: "",
  debug: "[filter] debug log by category (--debug, --verbose)",
  cd: "<dir> move the session, keep the conversation",
  pwd: "the folder of the session",
  permissions: "[allow|ask|deny <rule> | remove <rule>] the rules, with their file and the working folders",
  sandbox: "[mode auto-allow|regular|off | fallback allow|strict | exclude <pattern>] the sandbox",
  hooks: "the hooks, by event and matcher, with their file",
  memory: "the instruction and memory files of the session, to edit",
  plugin: "[install|enable|disable|uninstall|update|marketplace …] the plugins and their marketplaces",
};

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
      return { command: { type: "context" }, open: true };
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
      return { command: { type: "commands" }, sheet: "skills" };
    case "fast":
      return { command: { type: "fast", on: arg !== "off" } };
    case "resume":
      return arg ? { find: arg } : { command: { type: "resume" } };
    case "branch":
    case "fork":
      return { branch: arg };
    case "rename":
    case "name":
      return arg ? { rename: arg } : { say: say.usage };
    case "undo":
      return { command: { type: "undo" } };
    case "diff":
      return { command: { type: "diff", scope: arg === "session" ? "session" : "last_turn" }, diff: true };
    case "clear":
    case "reset":
    case "new":
      return { fresh: true };
    case "cost":
      return { say: say.cost };
    case "status":
      return { panel: true };
    case "config":
      return { config: true };
    case "exit":
    case "quit":
      return { exit: true };
    default:
      return { say: say.help };
  }
}

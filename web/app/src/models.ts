import type { Command } from "./gen/Command";
import type { Effort } from "./gen/Effort";
import type { ModelChoice } from "./gen/ModelChoice";
import { t } from "./i18n";

/** A preset of the palette: the model it shows and switches to, and the effort it sets. */
export type Preset = { label: string; model: string; effort: Effort | null };

/** The presets the palette offers; the session hears the model id and the effort apart. */
export const PRESETS: Preset[] = [
  { label: "opus-5.5", model: "claude-opus-5-5", effort: "high" },
  { label: "opus-5.5", model: "claude-opus-5-5", effort: "medium" },
  { label: "sonnet-5.5", model: "claude-sonnet-5-5", effort: "high" },
  { label: "gpt-5.2-codex", model: "gpt-5.2-codex", effort: null },
];

const EFFORTS = ["auto", "low", "medium", "high", "xhigh", "max"] as const;

/** An effort in the words of the interface (« Élevé »); what is sent stays the host's value. */
export const effortName = (e: string): string =>
  (EFFORTS as readonly string[]).includes(e) ? t(`effort.${e as (typeof EFFORTS)[number]}`) : e;

/** Not a model: the Router chooses at the next frontier (the TUI's `/model auto`). */
export const AUTO_MODEL = "auto";

/** The rows of `/model`: auto, then the session's own model when the host does not list it, then the host's. */
export const modelRows = (models: ModelChoice[], current: string): ModelChoice[] => [
  { name: AUTO_MODEL, efforts: [] },
  ...(current && !models.some((m) => m.name === current) ? [{ name: current, efforts: [] }] : []),
  ...models,
];

/** What a pick of `/model` sends: the model when it changes, then the effort when one was picked. */
export function modelPick(
  session: string,
  current: string,
  name: string,
  effort: Effort | "auto" | null,
): Command[] {
  const out: Command[] = name === current ? [] : [{ cmd: "set_model", id: session, model: name }];
  if (effort)
    out.push({
      cmd: "session",
      session,
      command: effort === "auto" ? { type: "auto_effort" } : { type: "effort", effort },
    });
  return out;
}

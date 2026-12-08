import type { Command } from "./gen/Command";
import type { Effort } from "./gen/Effort";
import type { ModelChoice } from "./gen/ModelChoice";

/** A preset of the palette: what it shows, the model it switches to, and the effort it sets. */
export type Preset = { label: string; model: string; effort: Effort | null };

/** The presets the palette offers; the session hears the model id and the effort apart. */
export const PRESETS: Preset[] = [
  { label: "opus-5.5 · high", model: "claude-opus-5-5", effort: "high" },
  { label: "opus-5.5 · medium", model: "claude-opus-5-5", effort: "medium" },
  { label: "sonnet-5.5 · high", model: "claude-sonnet-5-5", effort: "high" },
  { label: "gpt-5.2-codex", model: "gpt-5.2-codex", effort: null },
];

/** The rows of `/model`: the session's own model first when the host does not list it. */
export const modelRows = (models: ModelChoice[], current: string): ModelChoice[] =>
  current && !models.some((m) => m.name === current) ? [{ name: current, efforts: [] }, ...models] : models;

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

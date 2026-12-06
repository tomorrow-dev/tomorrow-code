import type { Command } from "./gen/Command";
import type { Effort } from "./gen/Effort";
import type { ModelChoice } from "./gen/ModelChoice";

/** The models the pickers offer, with their effort. */
export const MODELS = ["opus-5.5 · high", "opus-5.5 · medium", "sonnet-5.5 · high", "gpt-5.3-codex · high"];

/** The models a session's picker offers: the one it runs on first, then the others. */
export const modelsFor = (current: string): string[] =>
  current && !MODELS.includes(current) ? [current, ...MODELS] : MODELS;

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

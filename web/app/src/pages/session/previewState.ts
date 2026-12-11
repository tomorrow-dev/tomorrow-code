import { createSignal } from "solid-js";
import type { DiffScope } from "../../gen/DiffScope";
import type { Sheet } from "./slash";

/** The file whose preview sheet is open on the session page. */
export const [previewPath, setPreviewPath] = createSignal<string | null>(null);

/** `/status` asks the session page to open its panel; the count is the number of asks. */
export const [panelAsk, setPanelAsk] = createSignal(0);

/** What the diff panel shows: the edits of the session from one file of the feed, or what git says (`/diff`). */
export type DiffAsk = { from: "steps"; path: string } | { from: "git"; scope: DiffScope };

/** The diff panel of the session page, open on what it was asked for. */
export const [diffOpen, setDiffOpen] = createSignal<DiffAsk | null>(null);

/** The sheet a slash command opened on the session page. */
export const [sheet, setSheet] = createSignal<Sheet | null>(null);

/** A command `!` ran in the folder of a session, shown in its feed until the page closes. */
export type ShellRun = { session: string; command: string; code: number | null; output: string };

export const [shellRuns, setShellRuns] = createSignal<ShellRun[]>([]);

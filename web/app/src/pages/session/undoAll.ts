import { refusalQuiet } from "../../data";
import { loadStrings, say, t } from "../../i18n";
import { ask, toast } from "../../ui";

/** "Undo all": once confirmed by name, with the files listed, every file the session changed goes back as it was
 * before it. The daemon refuses a session whose commits are pushed, and says why. */
export async function undoAll(id: string, files: { path: string }[]) {
  await loadStrings("session");
  const n = files.length;
  const yes = t("session.undo_all.do", { n });
  const sure = await ask(t("session.undo_all.confirm"), { choices: [yes], detail: files.map((f) => f.path) });
  if (sure !== yes) return;
  const refused = await refusalQuiet({ cmd: "undo_session", id });
  if (refused === null) toast(t("session.undo_all.done", { n }));
  else toast(say(refused), { error: true, ms: 8000 });
}

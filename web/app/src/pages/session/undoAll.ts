import { dismiss, keep } from "../../activity/store";
import { refusalQuiet } from "../../data";
import type { Command } from "../../gen/Command";
import type { Reply } from "../../gen/Reply";
import { loadStrings, say, t } from "../../i18n";
import { http } from "../../net";
import { ask, toast } from "../../ui";

/** What the daemon says to `command`: its answer, or why it refused. */
async function answer(
  command: Command,
): Promise<{ text: string; action?: Command; label?: string } | string> {
  try {
    const res = await http(
      "/api/commands",
      { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(command) },
      { background: true },
    );
    if (!res.ok)
      return (await res.text().catch(() => "")).trim() || t("toast.failed", { status: String(res.status) });
    const reply = (await res.json()) as Reply;
    if (reply.reply !== "answer") return { text: "" };
    const next = reply.actions[0];
    return { text: say(reply.text), action: next?.command ?? undefined, label: next && say(next.label) };
  } catch {
    return t("toast.unreachable");
  }
}

/**
 * "Undo all": every file the session changed goes back as it was before it, at once, with "Redo" in the toast (the
 * files as they were are kept). Asked first only when local commits made since would stay in place; the daemon
 * refuses a session whose commits are pushed. `changed` hears that the files went back (true) or came again (false).
 */
export async function undoAll(id: string, changed?: (undone: boolean) => void) {
  await loadStrings("session");
  let got = await answer({ cmd: "undo_session", id, confirmed: false });
  if (typeof got !== "string" && got.action && got.label) {
    if ((await ask(got.text, { choices: [got.label] })) !== got.label) return;
    got = await answer(got.action);
  }
  if (typeof got === "string") return toast(say(got), { error: true, ms: 8000 });
  changed?.(true);
  const line = keep(got.text, { label: t("toast.redo"), run: () => void redo(id, changed) });
  toast(got.text, {
    ms: 8000,
    undoLabel: t("toast.redo"),
    undo: () => {
      dismiss(line);
      void redo(id, changed);
    },
  });
}

async function redo(id: string, changed?: (undone: boolean) => void) {
  const refused = await refusalQuiet({ cmd: "redo_session", id });
  if (refused !== null) return toast(say(refused), { error: true, ms: 8000 });
  changed?.(false);
  toast(t("session.undo_all.redone"));
}

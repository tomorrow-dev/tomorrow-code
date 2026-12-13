import { ask, send } from "../../data";
import { t } from "../../i18n";
import { navigate } from "../../router";
import { toast } from "../../ui";

/**
 * `/branch [--turns N] [name]`, "Brancher ici": a new session that goes on from the conversation of `session`,
 * whole or up to its `turns` first prompts.
 */
export async function branchSession(session: string, name = "", turns?: number) {
  const reply = await ask({
    cmd: "branch_session",
    id: session,
    ...(name ? { name } : {}),
    ...(turns ? { turns } : {}),
  });
  if (reply?.reply === "started") navigate(`/session?s=${reply.session}`);
  else if (reply) toast(t("session.branch_failed"), { error: true });
}

/** A new session in the folder of `session`, with its settings and its first prompt. */
export async function duplicateSession(session: string, failed: string) {
  const reply = await ask({ cmd: "duplicate_session", id: session });
  if (reply?.reply === "started") navigate(`/session?s=${reply.session}`);
  else if (reply) toast(failed, { error: true });
}

/** Hides `session` from the listings, as `tmrw archive`; the toast takes it back. */
export function archiveSession(session: string, message: string) {
  void send({ cmd: "archive_session", id: session, archived: true });
  toast(message, {
    undo: () => void send({ cmd: "archive_session", id: session, archived: false }),
  });
}

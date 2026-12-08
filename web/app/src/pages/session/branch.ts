import { ask } from "../../data";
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

import type { Command } from "../../gen/Command";
import type { Reply } from "../../gen/Reply";
import type { TrustScreen } from "../../gen/TrustScreen";

/** Sends `cmd`; a folder not trusted puts its screen first: a yes sends it again, a no gives "declined". */
export async function launch(
  ask: (cmd: Command) => Promise<Reply | null>,
  cmd: Command,
  gate: (screen: TrustScreen) => Promise<boolean>,
): Promise<Reply | null | "declined"> {
  const reply = await ask(cmd);
  if (reply?.reply !== "trust") return reply;
  return (await gate(reply.screen)) ? launch(ask, cmd, gate) : "declined";
}

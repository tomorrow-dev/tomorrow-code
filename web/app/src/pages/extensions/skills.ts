import type { Command } from "../../gen/Command";
import type { Reply } from "../../gen/Reply";
import { http } from "../../net";

/** Sends a command of the skills; its reply's text, or why the daemon refused it. */
export async function run(command: Command): Promise<{ ok: boolean; text: string }> {
  try {
    // The caller shows a refusal itself, near its form.
    const res = await http(
      "/api/commands",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(command),
      },
      { expect: [422] },
    );
    if (!res.ok) return { ok: false, text: await res.text() };
    if (res.status === 204) return { ok: true, text: "" };
    const reply = (await res.json()) as Reply;
    return { ok: true, text: reply.reply === "answer" ? reply.text : "" };
  } catch (e) {
    return { ok: false, text: String(e) };
  }
}

/** The `---` front matter of a `SKILL.md`, as its keys, and the body after it. */
export function split(text: string): { meta: Record<string, string>; body: string } {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(text);
  if (!m) return { meta: {}, body: text };
  const meta: Record<string, string> = {};
  for (const line of (m[1] ?? "").split(/\r?\n/)) {
    const at = line.indexOf(":");
    if (at > 0 && !/^\s/.test(line)) meta[line.slice(0, at).trim()] = line.slice(at + 1).trim();
  }
  return { meta, body: text.slice(m[0].length) };
}

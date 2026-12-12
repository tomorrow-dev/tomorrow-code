import { describe, expect, it } from "vitest";
import type { Reply } from "../../gen/Reply";
import { launch } from "./launch";

const screen = { folder: "/p", home: false, offer: null, changed: false, groups: [] };
const cmd = { cmd: "intent", text: "go", project: "/p", autonomous: null } as const;

describe("launch", () => {
  it("shows the trust screen, then sends the request again on yes", async () => {
    const replies: Reply[] = [
      { reply: "trust", screen },
      { reply: "started", session: "s1" },
    ];
    const asked: unknown[] = [];
    const reply = await launch(
      async (c) => {
        asked.push(c);
        return replies.shift() ?? null;
      },
      cmd,
      async (s) => s.folder === "/p",
    );
    expect(reply).toEqual({ reply: "started", session: "s1" });
    expect(asked).toHaveLength(2);
  });

  it("starts nothing when the folder is not trusted", async () => {
    const reply = await launch(
      async () => ({ reply: "trust", screen }),
      cmd,
      async () => false,
    );
    expect(reply).toBe("declined");
  });
});

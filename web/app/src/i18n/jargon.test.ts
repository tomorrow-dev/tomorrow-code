import { describe, expect, it } from "vitest";
import * as view from "../pages/view/strings";
import { en } from "./en";
import { fr } from "./fr";

/** The words of the glossary (docs/internal/design/v2/glossary.md) that never reach a screen. */
const JARGON =
  /\b(framing|scoping|pilot|autopilot|seen|accept|background session|objectif?|objective|node|slug|daemon|backlog|ticket|worktree|stack trace)\b/i;
/** The screens of the home and the states: the keys the person reads without opening anything. */
const SCREEN = /^(uy|home|state|err|page|tour|service)\./;
/** Words the code keeps for itself, said in a key only to be refused. */
const EXEMPT = new Set(["state.simulated"]);

const catalogs: Record<string, Record<string, string>> = {
  "core en": en,
  "core fr": fr,
  "view en": view.en,
  "view fr": view.fr,
};

describe.each(Object.entries(catalogs))("anti-jargon %s", (_, dict) => {
  const keys = Object.keys(dict).filter((k) => SCREEN.test(k) && !EXEMPT.has(k));

  it("the home and the states use no internal word", () => {
    for (const k of keys) expect(JARGON.exec(dict[k] as string), `${k}: ${dict[k]}`).toBeNull();
  });

  it("a card title or a summary line stays within the glossary lengths", () => {
    for (const k of keys) expect((dict[k] as string).length, k).toBeLessThanOrEqual(160);
  });
});

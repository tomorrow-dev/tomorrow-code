import { describe, expect, it } from "vitest";
import * as autonomy from "../pages/autonomie/strings";
import * as backlog from "../pages/backlog/strings";
import * as capacity from "../pages/capacite/strings";
import * as extensions from "../pages/extensions/strings";
import * as journal from "../pages/journal/strings";
import * as newSession from "../pages/nouvelle/strings";
import * as goals from "../pages/objectifs/strings";
import * as onboarding from "../pages/onboarding/strings";
import * as prs from "../pages/prs/strings";
import * as settings from "../pages/reglages/strings";
import * as session from "../pages/session/strings";
import * as sessions from "../pages/sessions/strings";
import * as systeme from "../pages/systeme/strings";
import * as daemon from "./daemon";
import { en } from "./en";
import { fr } from "./fr";

const catalogs = {
  core: { fr, en },
  goals,
  sessions,
  session,
  autonomy,
  backlog,
  capacity,
  journal,
  prs,
  extensions,
  daemon,
} as Record<string, { fr: Record<string, string>; en: Record<string, string> }>;

describe.each(Object.entries(catalogs))("catalogue %s", (_, c) => {
  it("English and French define the same keys", () => {
    expect(Object.keys(c.en).sort()).toEqual(Object.keys(c.fr).sort());
  });

  it("keep the same placeholders", () => {
    const vars = (text: string) => (text.match(/\{\w+\}/g) ?? []).sort();
    for (const key of Object.keys(c.fr))
      expect(vars(c.en[key] as string), key).toEqual(vars(c.fr[key] as string));
  });
});

describe("namespaces", () => {
  it("never share a key with the core", () => {
    const core = new Set(Object.keys(fr));
    for (const ns of [
      goals,
      sessions,
      session,
      autonomy,
      backlog,
      capacity,
      journal,
      prs,
      extensions,
      settings,
      systeme,
      daemon,
    ])
      for (const k of Object.keys(ns.fr)) expect(core.has(k), k).toBe(false);
  });
});

describe("say", () => {
  it("translates a phrase of the daemon and shows any other text as it is", async () => {
    const { loadStrings, say } = await import("./index");
    await loadStrings("daemon");
    expect(say("daemon.issue_close\u001f#12\u001fgithub:me/p")).toBe("Close issue #12 of github:me/p?");
    expect(say("daemon.approve")).toBe("Approve");
    expect(say("Refactor the router")).toBe("Refactor the router");
  });
});

describe("glossary", () => {
  const JARGON = /\b(framing|scoping|pilot|autopilot|seen|background session|objective|node|slug)\b/i;
  it("the questionnaire and the first launch show no internal word", () => {
    for (const lang of [en, fr, onboarding.en, onboarding.fr] as Record<string, string>[]) {
      for (const [key, text] of Object.entries(lang)) {
        if (/^(decide|first|start)\./.test(key)) expect(text, key).not.toMatch(JARGON);
      }
    }
  });
});

import { describe, expect, it } from "vitest";
import * as capacity from "../pages/capacite/strings";
import * as journal from "../pages/journal/strings";
import * as settings from "../pages/reglages/strings";
import * as systeme from "../pages/systeme/strings";
import { en } from "./en";
import { fr } from "./fr";

/** Words the glossary (docs/internal/design/v2/glossary.md) keeps off every screen. */
const BANNED = [
  /\bframing\b/i,
  /\bscoping\b/i,
  /\bpilot\b/i,
  /\bpilote\b/i,
  /\bautopilot/i,
  /\bautopilote/i,
  /\bbackground session\b/i,
  /\bobjective\b/i,
  /\bslug\b/i,
  /\bhôtes?\b/i,
  /\bhosts?\b/i,
  /\bworktrees?\b/i,
  /\bfleet\b/i,
  /\bflotte\b/i,
];

type Catalog = { fr: Record<string, string>; en: Record<string, string> };
/** The strings of the v2 screens of the settings, permissions, system, usage and journal pages. */
const V2: [string, Catalog, RegExp][] = [
  ["core", { fr, en }, /^lvl\./],
  ["settings", settings as Catalog, /^(set|perm)\./],
  ["system", systeme as Catalog, /^sys\.(ok|checking|cant|n_problems|detail|p\.|hosts$|add_host$|forget$)/],
  ["usage", capacity as Catalog, /^use\./],
  ["journal", journal as Catalog, /^jr\./],
];

describe("glossary: no internal word on the v2 screens", () => {
  for (const [name, catalog, scope] of V2) {
    for (const lang of ["fr", "en"] as const) {
      it(`${name} ${lang}`, () => {
        for (const [key, text] of Object.entries(catalog[lang])) {
          if (!scope.test(key)) continue;
          for (const word of BANNED) expect(text, `${key}: ${word}`).not.toMatch(word);
          if (key.endsWith("_h") || key.endsWith("_note") || key.endsWith("_why")) continue;
          if (/(title|said|^sys\.p\.[a-z]+$)/.test(key)) expect(text.length, key).toBeLessThanOrEqual(120);
        }
      });
    }
  }
});

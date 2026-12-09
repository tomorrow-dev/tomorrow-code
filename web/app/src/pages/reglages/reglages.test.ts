import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { SettingsSection } from "../../gen/SettingsSection";
import { en, fr } from "./strings";

const read = (name: string): SettingsSection[] =>
  JSON.parse(readFileSync(new URL(`../../../dev/fixtures/${name}.json`, import.meta.url), "utf8"));

/** A backtick, a key name (`guardProfile`, `validate_all`), a command (`tmrw auth list`), a variable (`TMRW_HOME`) or a flag. */
const JARGON =
  /`|[a-z]+_[a-z_]+|[a-z]+[A-Z][a-zA-Z]+|\btmrw (auth|config|api)\b|\b[A-Z][A-Z0-9]*_[A-Z0-9_]+\b|--[a-z]/;

describe("the text shown by default on Réglages", () => {
  for (const name of ["settings-global", "settings-project"]) {
    it(`says every setting of ${name} in plain words, in both languages`, () => {
      for (const sec of read(name)) {
        for (const it of sec.items) {
          for (const lang of ["fr", "en"] as const) {
            const tx = it[lang];
            expect(tx, `${it.key} has no ${lang} text`).toBeTruthy();
            for (const shown of [tx?.title ?? "", tx?.plain ?? "", tx?.placeholder ?? ""].map((x) =>
              x.replace(/OpenCode|Claude Code/g, ""),
            )) {
              expect(shown, `${it.key} (${lang}) reads like code`).not.toMatch(JARGON);
            }
            expect(tx?.plain.length ?? 0, `${it.key} (${lang}) is too long`).toBeLessThanOrEqual(120);
            expect(tx?.title.length ?? 0).toBeGreaterThan(0);
          }
        }
      }
    });
  }

  it("puts the level of autonomy first, and what is rare under Avancé", () => {
    for (const name of ["settings-global", "settings-project"]) {
      const ids = read(name).map((s) => s.id);
      expect(ids[0]).toBe("autonomie");
      expect(ids.at(-1)).toBe("avance");
      expect(ids.length).toBeLessThanOrEqual(6);
    }
  });

  it("has the same words in both languages", () => {
    expect(Object.keys(en).sort()).toEqual(Object.keys(fr).sort());
    for (const text of [...Object.values(fr), ...Object.values(en)]) expect(text).not.toMatch(/`/);
  });
});

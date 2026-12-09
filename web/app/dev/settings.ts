import { readFileSync } from "node:fs";
import type { ScopeInfo } from "../src/gen/ScopeInfo.ts";
import type { Setting } from "../src/gen/Setting.ts";
import type { SettingsDoc } from "../src/gen/SettingsDoc.ts";
import type { SettingsSection } from "../src/gen/SettingsSection.ts";
import type { SettingValue } from "../src/gen/SettingValue.ts";
import type { Snapshot } from "../src/gen/Snapshot.ts";

// The sections the real daemon serves, read at the user's scope and at a project's (`tmrw-config`'s schema, the
// grouping of `settings_page.rs`): only the values below are set by someone.
const read = (name: string): SettingsSection[] =>
  JSON.parse(readFileSync(new URL(`./fixtures/${name}.json`, import.meta.url), "utf8")) as SettingsSection[];
const GLOBAL = read("settings-global");
const PROJECT = read("settings-project");

// Values set per scope; everything else is inherited (global → project).
const overrides: Record<string, Record<string, SettingValue>> = {
  global: { lang: { t: "text", v: "fr" } },
  "tomorrow-code": {
    level: { t: "text", v: "autopilot" },
    budget: { t: "text", v: "25" },
  },
  "sycode-v1": { level: { t: "text", v: "validate_all" } },
};

function scopes(s: Snapshot): ScopeInfo[] {
  const list: ScopeInfo[] = [
    { id: "global", label: "Global", parent: null, file: "~/.config/tmrw/tmrw.jsonc", modified: 0 },
  ];
  for (const p of s.projects)
    list.push({ id: p.id, label: p.id, parent: "global", file: `${p.path}/.tmrw/tmrw.jsonc`, modified: 0 });
  for (const sc of list) sc.modified = Object.keys(overrides[sc.id] ?? {}).length;
  return list;
}

function tomlValue(v: SettingValue): string {
  switch (v.t) {
    case "list":
      return `[${v.v.map((x) => `"${x}"`).join(", ")}]`;
    case "text":
      return `"${v.v}"`;
    case "bool":
      return String(v.v);
    case "number":
      return String(v.v);
    case "auto":
      return '"auto"';
  }
}

export function settingsDoc(snapshot: Snapshot, scopeId: string): SettingsDoc {
  const all = scopes(snapshot);
  const scope = all.find((s) => s.id === scopeId) ?? (all[0] as ScopeInfo);
  const own = overrides[scope.id] ?? {};
  const sections = (scope.id === "global" ? GLOBAL : PROJECT)
    .map((sec) => ({
      ...sec,
      items: sec.items.map((it): Setting => {
        const value = own[it.key] ?? overrides.global?.[it.key] ?? it.value;
        const from = own[it.key] ? scope.id : overrides.global?.[it.key] ? "global" : it.from;
        return { ...it, value, from, modified: from === scope.id };
      }),
    }))
    .filter((sec) => sec.items.length > 0);
  const toml =
    Object.entries(own)
      .map(([k, v]) => `${k} = ${tomlValue(v)}`)
      .join("\n") || "";
  return { scope, scopes: all, sections, toml, needs_ticket_source: null };
}

export function setSetting(scope: string, key: string, value: SettingValue | null): void {
  const o = (overrides[scope] ??= {});
  if (value === null) delete o[key];
  else o[key] = value;
}

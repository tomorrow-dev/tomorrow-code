import { createSignal } from "solid-js";
import { http } from "../net";
import { en } from "./en";
import type { CoreKey } from "./fr";

export type Locale = "en" | "fr";

type GoalsKey = keyof typeof import("../pages/objectifs/strings").fr;
type SessionsKey = keyof typeof import("../pages/sessions/strings").fr;
type SessionKey = keyof typeof import("../pages/session/strings").fr;
type CapKey = keyof typeof import("../pages/capacite/strings").fr;
type JournalKey = keyof typeof import("../pages/journal/strings").fr;
type PrsKey = keyof typeof import("../pages/prs/strings").fr;
type ExtKey = keyof typeof import("../pages/extensions/strings").fr;
type SettingsKey = keyof typeof import("../pages/reglages/strings").fr;
type SysKey = keyof typeof import("../pages/systeme/strings").fr;
type NewKey = keyof typeof import("../pages/nouvelle/strings").fr;
type CodeKey = keyof typeof import("../pages/code/strings").fr;
type OnboardingKey = keyof typeof import("../pages/onboarding/strings").fr;
type ComposerKey = keyof typeof import("../pages/view/strings").fr;
type BacklogKey = keyof typeof import("../pages/backlog/strings").fr;
type DoingKey = keyof typeof import("../doing/strings").fr;
type TicketsKey = keyof typeof import("../pages/tickets/strings").fr;
/** Every key of the interface: the core ones and those of the pages, which load with their page. */
export type Key =
  | CoreKey
  | GoalsKey
  | SessionsKey
  | SessionKey
  | TicketsKey
  | BacklogKey
  | CapKey
  | JournalKey
  | PrsKey
  | ExtKey
  | SettingsKey
  | SysKey
  | NewKey
  | CodeKey
  | OnboardingKey
  | ComposerKey
  | DoingKey;

type Dict = Record<string, string>;
interface Strings {
  fr: Dict;
  en: Dict;
}

/** Page strings, split from the core so the first screen does not carry the other pages' text. */
const NAMESPACES: Record<string, () => Promise<Strings>> = {
  goals: () => import("../pages/objectifs/strings"),
  sessions: () => import("../pages/sessions/strings"),
  session: () => import("../pages/session/strings"),
  tickets: () => import("../pages/tickets/strings"),
  backlog: () => import("../pages/backlog/strings"),
  journal: () => import("../pages/journal/strings"),
  prs: () => import("../pages/prs/strings"),
  extensions: () => import("../pages/extensions/strings"),
  settings: () => import("../pages/reglages/strings"),
  system: () => import("../pages/systeme/strings"),
  newSession: () => import("../pages/nouvelle/strings"),
  capacity: () => import("../pages/capacite/strings"),
  code: () => import("../pages/code/strings"),
  onboarding: () => import("../pages/onboarding/strings"),
  composer: () => import("../pages/view/strings"),
  doing: () => import("../doing/strings"),
  daemon: () => import("./daemon"),
};
export type Namespace = keyof typeof NAMESPACES;

const STORAGE = "tmrw.locale";

/** The language of the person: the `lang` setting of tmrw when it names one, else the language the daemon speaks
 * (the label of that setting is written in it, which follows the system locale), else the browser's. */
async function daemonLocale(): Promise<Locale | null> {
  const known = sessionStorage.getItem(STORAGE);
  if (known === "fr" || known === "en") return known;
  try {
    const res = await http("/api/settings?scope=global", undefined, {
      background: true,
      expect: [401, 403, 404, 501],
    });
    if (!res.ok) return null;
    const doc = (await res.json()) as {
      sections: { items: { key: string; label: string; value: { t: string; v: unknown } }[] }[];
    };
    const item = doc.sections.flatMap((s) => s.items).find((i) => i.key === "lang");
    if (!item) return null;
    const set = item.value.t === "text" ? String(item.value.v).toLowerCase() : "";
    const found: Locale = set.startsWith("fr")
      ? "fr"
      : set.startsWith("en")
        ? "en"
        : item.label === "Langue"
          ? "fr"
          : "en";
    sessionStorage.setItem(STORAGE, found);
    return found;
  } catch {
    return null;
  }
}

const initial = async (): Promise<Locale> => {
  const saved = localStorage.getItem(STORAGE);
  if (saved === "fr" || saved === "en") return saved;
  return (await daemonLocale()) ?? (navigator.language.startsWith("fr") ? "fr" : "en");
};

const [locale, setLocaleSignal] = createSignal<Locale>("en");
const [dict, setDict] = createSignal<Dict>(en);
const loaded = new Map<string, Strings>();
let core: Dict = en;

const merge = (lang: Locale): Dict => {
  const out: Dict = { ...core };
  for (const s of loaded.values()) Object.assign(out, s[lang]);
  return out;
};

/** English is bundled; French is a separate chunk, loaded only for French users. */
export async function setLocale(next: Locale, remember = false): Promise<void> {
  core = next === "fr" ? (await import("./fr")).fr : en;
  setLocaleSignal(next);
  setDict(merge(next));
  document.documentElement.lang = next;
  if (remember) localStorage.setItem(STORAGE, next);
}

/** Loads the strings of a page; the page renders only once they are there. */
export async function loadStrings(ns: Namespace | Namespace[]): Promise<void> {
  for (const name of Array.isArray(ns) ? ns : [ns]) {
    const load = NAMESPACES[name];
    if (!load || loaded.has(name)) continue;
    loaded.set(name, await load());
  }
  setDict(merge(locale()));
}

export const initLocale = (): Promise<void> =>
  initial()
    .then((l) => setLocale(l))
    .then(() => loadStrings("daemon"));
export { locale };

/** Resolves the `(s)` of a text for the count `n`: French writes 0 and 1 in the singular, English only 1. */
const plural = (text: string, n: number): string =>
  text.replace(/\(s\)/g, (locale() === "fr" ? n >= 2 : n !== 1) ? "s" : "");

export function t(key: Key, vars?: Record<string, string | number>): string {
  const text = dict()[key] ?? key;
  if (!vars) return text;
  const filled = text.replace(/\{(\w+)\}/g, (_, name: string) => String(vars[name] ?? ""));
  return typeof vars.n === "number" ? plural(filled, vars.n) : filled;
}

/** A text of the daemon: the key of one of its strings and the values of its places, separated by U+001F; any other
 * text is shown as it is. */
export function say(text: string): string {
  const [key = "", ...values] = text.split("\u001f");
  const known = dict()[key];
  if (known === undefined) return text;
  const filled = known.replace(/\{(\d)\}/g, (_, i: string) => values[Number(i)] ?? "");
  const n = Number(values[0]);
  return Number.isFinite(n) ? plural(filled, n) : filled;
}

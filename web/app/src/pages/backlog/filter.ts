import { projectName } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";

/** What a filter reads of an item; the optional fields wait for the tracked-field types. */
export interface Row {
  item: BacklogItem;
  milestone: string;
  priority?: string;
  labels?: string[];
  fields?: Record<string, string>;
}

const KEYS: Record<string, string> = {
  status: "status",
  état: "status",
  etat: "status",
  milestone: "milestone",
  jalon: "milestone",
  priority: "priority",
  priorité: "priority",
  priorite: "priority",
  label: "label",
  étiquette: "label",
  etiquette: "label",
  who: "who",
  qui: "who",
  project: "project",
  projet: "project",
};

const STATUS: Record<string, string[]> = {
  todo: ["todo"],
  "à-faire": ["todo"],
  afaire: ["todo"],
  doing: ["doing", "blocked", "test"],
  "en-cours": ["doing", "blocked", "test"],
  encours: ["doing", "blocked", "test"],
  done: ["done"],
  fini: ["done"],
  terminé: ["done"],
  proposed: ["proposed"],
  proposé: ["proposed"],
  blocked: ["blocked"],
  bloqué: ["blocked"],
  test: ["test"],
};

const norm = (s: string) => s.toLowerCase();

function matches(row: Row, key: string, value: string): boolean {
  const v = norm(value);
  if (key === "status") return (STATUS[v] ?? [v]).includes(row.item.status);
  if (key === "milestone") return norm(row.milestone).includes(v);
  if (key === "project") return norm(projectName(row.item.project)).includes(v);
  if (key === "priority") return norm(row.priority ?? "normal") === v;
  if (key === "label") return (row.labels ?? []).some((l) => norm(l) === v);
  if (key === "who") {
    const agent = row.item.assignee === "agent";
    if (v === "agent") return agent;
    return ["me", "moi", "toi", "you"].includes(v) ? !agent : false;
  }
  if (key.startsWith("field.")) return norm(row.fields?.[key.slice(6)] ?? "") === v;
  return false;
}

/**
 * The text filter of the work views: `key:value` words are ANDed, a comma inside a value is OR, any other word
 * must appear in the title. An unknown key is read as plain text so that nothing silently hides everything.
 */
export function parseFilter(text: string): (row: Row) => boolean {
  const terms = text
    .trim()
    .split(/\s+/)
    .filter(Boolean)
    .map((word) => {
      const at = word.indexOf(":");
      const raw = at > 0 ? norm(word.slice(0, at)) : "";
      const key = KEYS[raw] ?? (raw.startsWith("field.") ? raw : "");
      return key
        ? {
            key,
            values: word
              .slice(at + 1)
              .split(",")
              .filter(Boolean),
          }
        : { key: "", values: [word] };
    });
  return (row) =>
    terms.every(({ key, values }) =>
      key === ""
        ? norm(row.item.title).includes(norm(values[0] as string))
        : values.length === 0 || values.some((v) => matches(row, key, v)),
    );
}

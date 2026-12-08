import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Command } from "../../gen/Command";
import type { Key } from "../../i18n";

/** What the person said, in a word: the verb of the sentence and what follows it. */
export type Verb =
  | "yes"
  | "later"
  | "pause"
  | "resume"
  | "remove"
  | "first"
  | "last"
  | "up"
  | "down"
  | "rename"
  | "detail"
  | "create";

export interface Said {
  verb: Verb;
  /** What the verb applies to: a title, an id, a status, a project. */
  rest: string;
  /** The new title of a rename. */
  to?: string;
}

/** Lower case, no accents, single spaces: the sentence as the parser reads it. */
export const plain = (text: string): string =>
  text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[’']/g, "'")
    .replace(/\s+/g, " ")
    .trim();

const VERBS: [Verb, RegExp][] = [
  ["yes", /^(ok|oui|yes|d'accord|accepte|accept|valide|approve)\b/],
  ["later", /^(plus tard|later|snooze)\b/],
  ["resume", /^(reprends?|reprenez|relance|resume|unpause)\b/],
  ["pause", /^(mets? en pause|mettre en pause|met en pause|pause|put on hold|hold)\b/],
  ["remove", /^(supprime|supprimer|efface|retire|enleve|delete|remove|drop)\b/],
  ["first", /^(en premier|premier|first|top)\b/],
  ["last", /^(en dernier|dernier|last|bottom)\b/],
  ["up", /^(monte|remonte|up|move up)\b/],
  ["down", /^(descends|descend|baisse|down|move down)\b/],
  ["detail", /^(detail|ouvre|open|modifie|edit)\b/],
  ["create", /^(ajoute|ajouter|cree|creer|nouveau|nouvelle|add|new|create)\b/],
];

/** The sentence cut into its verb and its object; a sentence with no verb creates an item. */
export function parse(text: string): Said | null {
  const raw = text.trim().replace(/\s+/g, " ");
  const said = plain(raw);
  if (!said) return null;
  const rename = /^(?:renomme|rename)\s+(.+?)\s+(?:en|to|as)\s+(.+)$/i.exec(text.trim());
  if (rename) return { verb: "rename", rest: rename[1] ?? "", to: (rename[2] ?? "").trim() };
  const tail = /^(.+?)\s+(en premier|first|en dernier|last)$/.exec(said);
  if (tail && !VERBS.some(([, re]) => re.test(said)))
    return {
      verb: /premier|first/.test(tail[2] ?? "") ? "first" : "last",
      rest: raw.slice(0, tail[1]?.length ?? 0),
    };
  for (const [verb, re] of VERBS) {
    const m = re.exec(said);
    if (m) return { verb, rest: raw.slice(m[0].length).trim() };
  }
  return { verb: "create", rest: raw };
}

const STATUS_WORDS: [RegExp, BacklogStatus][] = [
  [/^(propose|proposes|proposed)$/, "proposed"],
  [/^(a faire|todo|to do)$/, "todo"],
  [/^(en cours|doing|in progress)$/, "doing"],
  [/^(prets? a tester|test|ready to test)$/, "test"],
  [/^(livres?|termines?|done|delivered)$/, "done"],
  [/^(en pause|bloques?|blocked|paused)$/, "blocked"],
];

const FILLER = /^(?:(?:tout|tous|toute|toutes|all)\s+)?(?:(?:les|le|la|l'|the|mes|my|des)\s*)*/;

/** The items a phrase designates: an id, a status (« les proposés »), everything, or words of a title. */
export function designate(rest: string, items: BacklogItem[]): BacklogItem[] {
  const said = plain(rest).replace(/^#/, "");
  if (!said) return [];
  const open = items.filter((i) => i.status !== "done");
  if (/^(tout|tous|toutes|all|everything)$/.test(said)) return open;
  const byId = items.filter((i) => i.id === said);
  if (byId.length) return byId;
  const subject = said.replace(FILLER, "").trim();
  for (const [re, status] of STATUS_WORDS)
    if (re.test(subject)) return items.filter((i) => i.status === status);
  const words = subject.split(" ").filter(Boolean);
  if (!words.length) return [];
  return items.filter((i) => {
    const title = plain(i.title);
    return words.every((w) => title.includes(w));
  });
}

export interface Pilot {
  id: string;
  name: string;
}

export interface Context {
  items: BacklogItem[];
  projects: Pilot[];
  /** The project in scope; empty for all. */
  scope: string;
  send: (cmd: Command) => Promise<boolean>;
  /** The items as the daemon has them now (after a creation, to find its id). */
  reload: () => Promise<BacklogItem[]>;
}

/** What the bar will do, said before and after, with the way back. */
export interface Plan {
  message: { key: Key; vars: Record<string, string | number> };
  /** The lines of the preview; it is shown before acting when there are any. */
  preview: string[];
  run: () => Promise<boolean>;
  undo: () => Promise<void>;
}

export interface Refusal {
  refusal: Key;
  vars?: Record<string, string | number>;
}

const what = (items: BacklogItem[]): string | number =>
  items.length === 1 ? (items[0]?.title ?? "") : items.length;

/** Plans the sentence: a plan to run (after its preview when it has one), or the reason it cannot be. */
export function plan(said: Said, ctx: Context): Plan | Refusal {
  const { send } = ctx;
  const sendAll = async (cmds: Command[]) => {
    let ok = true;
    for (const cmd of cmds) ok = (await send(cmd)) && ok;
    return ok;
  };
  const project = ctx.projects.find((p) => plain(p.name) === plain(said.rest));
  const inScope = ctx.items.filter((i) => !ctx.scope || i.project === ctx.scope);

  if (said.verb === "create") {
    const target = ctx.scope || (ctx.projects.length === 1 ? (ctx.projects[0]?.id ?? "") : "");
    if (!target) return { refusal: "tell.which_project" };
    const known = new Set(ctx.items.map((i) => i.id));
    let made: string | null = null;
    return {
      message: { key: "tell.created", vars: { what: said.rest } },
      preview: [],
      run: async () => {
        const ok = await send({ cmd: "backlog_create", project: target, title: said.rest, milestone: null });
        if (ok)
          made = (await ctx.reload()).find((i) => !known.has(i.id) && i.title === said.rest)?.id ?? null;
        return ok;
      },
      undo: async () => {
        if (made) await send({ cmd: "backlog_remove", id: made });
      },
    };
  }

  if ((said.verb === "pause" || said.verb === "resume") && project) {
    const enabled = said.verb === "resume";
    return {
      message: { key: enabled ? "tell.pilot_on" : "tell.pilot_off", vars: { what: project.name } },
      preview: [],
      run: () => send({ cmd: "set_project_pilot", project: project.id, enabled }),
      undo: async () =>
        void (await send({ cmd: "set_project_pilot", project: project.id, enabled: !enabled })),
    };
  }

  const found = designate(said.rest, inScope);
  if (found.length === 0) return { refusal: "tell.none", vars: { text: said.rest } };
  const names = found.map((i) => i.title);
  const vars = { what: what(found) };

  if (said.verb === "pause" || said.verb === "resume") {
    const to: BacklogStatus = said.verb === "pause" ? "blocked" : "todo";
    const changing = found.filter((i) =>
      said.verb === "pause" ? i.status !== "blocked" : i.status === "blocked",
    );
    const list = changing.length ? changing : found;
    return {
      message: { key: said.verb === "pause" ? "tell.paused" : "tell.resumed", vars },
      preview: list.length > 1 ? list.map((i) => i.title) : [],
      run: () => sendAll(list.map((i) => ({ cmd: "backlog_set_status", id: i.id, status: to }))),
      undo: async () =>
        void (await sendAll(list.map((i) => ({ cmd: "backlog_set_status", id: i.id, status: i.status })))),
    };
  }

  if (said.verb === "remove") {
    return {
      message: { key: "tell.removed", vars },
      preview: names,
      run: () => sendAll(found.map((i) => ({ cmd: "backlog_remove", id: i.id }))),
      undo: async () =>
        void (await sendAll(found.map((i) => ({ cmd: "backlog_restore", project: i.project, id: i.id })))),
    };
  }

  // The rest acts on one item.
  const [item] = found;
  if (!item || found.length > 1) return { refusal: "tell.one" };

  if (said.verb === "rename") {
    const title = (said.to ?? "").trim();
    if (!title) return { refusal: "tell.none", vars: { text: said.rest } };
    return {
      message: { key: "tell.renamed", vars: { what: item.title } },
      preview: [],
      run: () => send({ cmd: "backlog_rename", id: item.id, title }),
      undo: async () => void (await send({ cmd: "backlog_rename", id: item.id, title: item.title })),
    };
  }

  // The order of the item among those of its project.
  const own = ctx.items.filter((i) => i.project === item.project);
  const at = own.findIndex((i) => i.id === item.id);
  const others = own.filter((i) => i.id !== item.id);
  const prev = own[at - 1];
  const next = own[at + 1];
  const goal: { before: string | null; after: string | null } | null =
    said.verb === "first"
      ? others[0] && at > 0
        ? { before: others[0].id, after: null }
        : null
      : said.verb === "last"
        ? others.at(-1) && at < own.length - 1
          ? { before: null, after: others.at(-1)?.id ?? null }
          : null
        : said.verb === "up"
          ? prev
            ? { before: prev.id, after: null }
            : null
          : next
            ? { before: null, after: next.id }
            : null;
  if (!goal) return { refusal: "tell.already" };
  const back = next ? { before: next.id, after: null } : { before: null, after: prev?.id ?? null };
  return {
    message: { key: "tell.moved", vars: { what: item.title } },
    preview: [],
    run: () => send({ cmd: "backlog_move", id: item.id, ...goal }),
    undo: async () => void (await send({ cmd: "backlog_move", id: item.id, ...back })),
  };
}

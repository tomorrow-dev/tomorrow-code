import { readFileSync } from "node:fs";
import type { BackgroundTask } from "../src/gen/BackgroundTask.ts";
import type { Decision } from "../src/gen/Decision.ts";
import type { Lever } from "../src/gen/Lever.ts";
import type { Session } from "../src/gen/Session.ts";
import type { Snapshot } from "../src/gen/Snapshot.ts";
import type { Ticket } from "../src/gen/Ticket.ts";

export type Scenario = "default" | "load" | "empty" | "extreme" | "real" | "agents";

/** Fixture of the default scenario: timestamps are offsets in seconds from "now", rebased on load. */
const fixture = JSON.parse(
  readFileSync(new URL("./fixtures/default.json", import.meta.url), "utf8"),
) as Snapshot;

const add = (now: number, t: number | null): number | null => (t === null ? null : now + t);

function rebase(s: Snapshot, now: number): Snapshot {
  const out = structuredClone(s);
  for (const d of out.decisions) {
    d.created_at += now;
    if (d.due_at != null) d.due_at += now;
  }
  for (const x of out.sessions) {
    x.started_at += now;
    x.ended_at = add(now, x.ended_at);
    for (const g of x.segments) {
      g.from += now;
      g.to = add(now, g.to);
    }
  }
  for (const p of out.projects) p.synced_at = add(now, p.synced_at);
  for (const o of out.objectives) {
    o.started_at += now;
    o.due += now;
    o.forecast = add(now, o.forecast);
  }
  for (const a of out.accounts) {
    if (a.usage.kind === "subscription") {
      a.usage.window_5h_resets_at += now;
      a.usage.window_7d_resets_at += now;
    }
  }
  for (const c of out.capacity) c.day += now;
  for (const f of out.feed) f.at += now;
  for (const d of out.delivered) d.at += now;
  for (const p of out.periods) {
    p.from += now;
    p.to += now;
  }
  return out;
}

const now = () => Math.floor(Date.now() / 1000);

/** Tickets and levers of the objective pages (fixture, not part of the snapshot). */
export const extra = JSON.parse(readFileSync(new URL("./fixtures/extra.json", import.meta.url), "utf8")) as {
  tickets: Ticket[];
  levers: Record<string, Lever[]>;
};

/** A decision or session of the stream, derived from the fixture ones. */
export function makeDecision(i: number): Decision {
  const base = rebase(fixture, now()).decisions;
  const d = structuredClone(base[i % base.length] as Decision);
  return { ...d, id: `d${i}`, title: `${d.title} (${i})`, impact: 1000 - i, created_at: now() };
}

export function makeSession(i: number): Session {
  const base = rebase(fixture, now()).sessions;
  const s = structuredClone(base[i % base.length] as Session);
  return { ...s, id: `s${i}`, title: `${s.title} (${i})`, started_at: now() - (i % 40) * 60 };
}

/** What a session at work runs in the background: a command with its journal, an agent and one already done. */
function running(at: number): BackgroundTask[] {
  return [
    {
      id: "bg-test",
      kind: "command",
      name: "cargo test --workspace",
      label: "Suite complète",
      state: "working",
      started_at: at - 140,
      ended_at: null,
      report: "",
      output: "/tmp/tmrw-bg-test.log",
      seen_at: at - 2,
    },
    {
      id: "bg-explore",
      kind: "agent",
      name: "explore",
      label: "Cherche les autres bornes de contexte",
      state: "working",
      started_at: at - 75,
      ended_at: null,
      report: "",
      doing: "Lit `crates/tmrw-context/src/budget.rs`",
      tool: "Read",
      seen_at: at - 4,
    },
    {
      id: "bg-fmt",
      kind: "command",
      name: "cargo fmt --all --check",
      label: "Formatage",
      state: "done",
      started_at: at - 300,
      ended_at: at - 290,
      report: "Aucun écart.",
      output: "/tmp/tmrw-bg-fmt.log",
    },
  ];
}

export function snapshot(scenario: Scenario, seq: number): Snapshot {
  const base = rebase(fixture, now());
  base.seq = seq;
  if (scenario === "empty")
    return { ...base, projects: [], decisions: [], sessions: [], objectives: [], feed: [], delivered: [] };
  if (scenario === "load") {
    // A long session that waits on a permission and a question, and background tasks on a session at work.
    const at = now();
    const sse = base.sessions.find((x) => x.id === "sse") as Session;
    const long: Session = {
      ...structuredClone(sse),
      id: "long",
      title: "Flux SSE de Gemini : la journée complète",
      branch: "fix/sse-utf8",
      state: "waiting",
      status: "attend ton accord pour pousser",
      started_at: at - 32 * 600,
    };
    return {
      ...base,
      decisions: Array.from({ length: 145 }, (_, i) => makeDecision(i)),
      sessions: [
        long,
        ...base.sessions.map((x) => (x.id === "ctx" ? { ...x, running: running(at) } : x)),
        ...Array.from({ length: 106 }, (_, i) => makeSession(i + 100)),
      ],
    };
  }
  if (scenario === "extreme") return extreme(base);
  if (scenario === "real") return real(base);
  if (scenario === "agents") return agents(base);
  return base;
}

/** What a daemon of 0.1.4 sent: one session at work that said nothing yet, two done and one failed, none with a title
 * (the title is the one of their item) and none with a branch. */
function agents(base: Snapshot): Snapshot {
  const out = structuredClone(base);
  const at = now();
  const row = (id: string, item: string, state: Session["state"], started: number, ended: number | null) => ({
    id,
    title: "",
    project: "tomorrow-code",
    branch: "",
    state,
    status: state === "failed" ? "daemon.session_stopped" : "",
    account: "perso",
    started_at: at - started,
    ended_at: ended === null ? null : at - ended,
    objective: null,
    ticket: `tracked:tomorrow-code#item:${item}`,
    segments: [],
    running: [],
  });
  out.sessions = [
    {
      ...row("c249432f", "k7m2", "working", 95, null),
      doing: { kind: "read", target: "src/pay.ts", at: at - 5 },
    },
    row("a1b2c3d4", "d2f6", "done", 5400, 3600),
    row("e5f6a7b8", "h5j1", "done", 9000, 7200),
    row("0f9e8d7c", "r8t4", "failed", 1800, 1500),
  ];
  return out;
}

/** Texts no layout expects: one word of 2 000 characters, a deep path, a URL, inline code, nothing. */
const EXTREMES = [
  "x".repeat(2000),
  `/home/someone/${"very-deep-directory/".repeat(40)}file.rs`,
  `https://example.com/${"segment/".repeat(60)}?q=${"y".repeat(200)}`,
  `Run \`cargo test -p ${"tmrw-".repeat(60)}core\` then \`${"z".repeat(300)}\``,
  "",
];

/** The default snapshot, its free texts replaced by the extreme ones and its numbers set to zero. */
function extreme(base: Snapshot): Snapshot {
  const out = structuredClone(base);
  const pick = (i: number) => EXTREMES[i % EXTREMES.length] as string;
  out.decisions = out.decisions.map((d, i) => ({
    ...d,
    title: pick(i) || pick(i + 1),
    context: pick(i + 1),
    impact_label: "",
    estimate_secs: 0,
    action: pick(i + 2),
    recommended: pick(i + 3),
  }));
  out.sessions = out.sessions.map((x, i) => ({
    ...x,
    title: pick(i) || pick(i + 1),
    branch: pick(i + 1),
    status: pick(i + 2),
    ticket: pick(i + 3),
  }));
  out.projects = out.projects.map((p, i) => ({
    ...p,
    path: pick(i + 1),
    branch: pick(i),
    repo: pick(i + 2),
  }));
  out.objectives = out.objectives.map((o, i) => ({ ...o, name: pick(i) || pick(i + 1) }));
  out.hosts = out.hosts.map((h, i) => ({ ...h, detail: pick(i + 1) }));
  out.feed = out.feed.map((f, i) => ({ ...f, text: pick(i) }));
  out.delivered = out.delivered.map((d, i) => ({ ...d, title: pick(i) || pick(i + 1) }));
  return out;
}

/** The free texts a page shows, by field name: the ones `extremize` replaces. */
const TEXT_KEYS = new Set([
  "title",
  "summary",
  "text",
  "what",
  "body",
  "command",
  "excerpt",
  "branch",
  "path",
  "worktree",
  "ticket",
  "author",
  "changes",
  "pins",
  "labels",
  "detail",
]);

/** Any payload of the fake daemon (session detail, tickets, PRs, delivery), its free texts made extreme. */
export function extremize<T>(value: T): T {
  let n = 0;
  const walk = (v: unknown, key?: string): unknown => {
    if (typeof v === "string") return key && TEXT_KEYS.has(key) ? EXTREMES[n++ % EXTREMES.length] : v;
    if (Array.isArray(v)) return v.map((x) => walk(x, key));
    if (v && typeof v === "object")
      return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, walk(x, k)]));
    return v;
  };
  return walk(value) as T;
}

/** Invented items of a backlog file: the shape and length of a real one (a sentence of about 200 characters, with code). */
const BACKLOG_TITLES = [
  "Mettre en place le gabarit de l'application avec `pnpm`, la configuration stricte de `tsconfig.json` et un fichier `.npmrc` qui fige les versions exactes de chaque dépendance du projet",
  "Écrire la page de liste des tâches : affichage groupé par jour, tri par échéance, état vide illustré et raccourcis clavier pour ajouter, cocher et supprimer une tâche sans quitter le clavier",
  "Persister les tâches dans `localStorage` avec un schéma versionné, une migration de la première version et un test qui vérifie qu'une donnée corrompue ne bloque pas le démarrage de l'application",
  "Ajouter le filtre par étiquette : puces cliquables sous le champ de saisie, compteur par étiquette, mémorisation du filtre actif dans l'adresse de la page pour pouvoir le partager facilement",
  "Brancher la synchronisation avec le serveur de sauvegarde : file d'attente hors ligne, reprise après coupure du réseau, résolution des conflits en gardant la modification la plus récente de chaque champ",
  "Préparer le thème sombre : variables CSS pour les couleurs, respect de `prefers-color-scheme`, bouton de bascule accessible au clavier et vérification du contraste de chaque texte avec l'outil d'audit",
  "Découper `App.tsx` en composants testables : en-tête, liste, ligne de tâche, formulaire, avec des propriétés typées et un test de rendu par composant pour figer le comportement attendu avant la refonte",
  "Mettre en place l'intégration continue locale : un script `check` qui enchaîne le lint, le typage, les tests et la construction, avec une sortie lisible et un code de retour non nul au premier échec",
  "Gérer les dates récurrentes : tous les jours, chaque semaine, le dernier vendredi du mois, avec un aperçu des trois prochaines occurrences et la possibilité de sauter une occurrence sans casser la série",
  "Rendre l'interface utilisable sur téléphone : cibles tactiles de 44 pixels, geste de balayage pour terminer une tâche, barre d'ajout fixée en bas et aucun défilement horizontal à 375 pixels de large",
  "Documenter le projet : un `README.md` qui explique l'installation, les commandes utiles, l'organisation des dossiers et la manière d'ajouter une nouvelle fonctionnalité en suivant les conventions du dépôt",
  "Exporter et importer les tâches au format JSON : bouton dans les réglages, validation du fichier à l'import, message clair en cas d'erreur et aperçu du nombre de tâches qui seront ajoutées ou remplacées",
];

/** A framing wave as the planner files it: 2 to 4 answers per question, the recommended one first, 80 characters at most. */
const FRAMING_QUESTIONS = [
  {
    id: "inbox/framing-0",
    text: "Où ranger les tâches de l'application ?",
    options: [
      "Dans le navigateur, sans compte",
      "Sur un serveur, avec un compte",
      "Dans un fichier à exporter",
    ],
  },
  {
    id: "inbox/framing-q2",
    text: "Faut-il une synchronisation hors ligne dès la première version ?",
    options: ["Non, plus tard", "Oui, avec reprise après coupure"],
  },
  {
    id: "inbox/framing-q3",
    text: "Quel style pour l'interface ?",
    options: [
      "Sobre, clair et sombre selon l'appareil",
      "Coloré",
      "Celui d'une autre application que tu me montres",
      "Je ne sais pas",
    ],
  },
  {
    id: "inbox/framing-q4",
    text: "Quels appareils d'abord ?",
    options: ["Téléphone et ordinateur", "Ordinateur seulement", "Téléphone seulement"],
  },
];

/** The default snapshot with the shape of a real project that was just framed: one project whose tickets come from a
 * backlog file, and one scoping decision per question, all titled with their kind. */
function real(base: Snapshot): Snapshot {
  const out = structuredClone(base);
  const project = {
    ...(out.projects[0] as Snapshot["projects"][number]),
    id: "totolist",
    path: "/home/someone/totolist",
    github: false,
    repo: null,
    ticket_source: "backlog_file" as const,
    backlog_file: "docs/backlog.md",
    tickets: BACKLOG_TITLES.length,
    autonomy: "cautious" as const,
  };
  out.projects = [project];
  out.objectives = [];
  out.decisions = BACKLOG_TITLES.concat(BACKLOG_TITLES.slice(0, 4)).map((title, i) => ({
    id: `framing-${i}`,
    kind: "scoping" as const,
    title: "framing",
    context: "",
    impact: 1000 - i,
    impact_label: "",
    signal: "good" as const,
    estimate_secs: 30,
    created_at: now() - i * 30,
    action: "daemon.accept",
    recommended: title.slice(0, 120),
    objective: null,
    project: project.id,
    outside_envelope: false,
    detail: {
      kind: "scoping" as const,
      // The first one is a framing of four questions, each with its answers, long ones included.
      questions:
        i === 0
          ? FRAMING_QUESTIONS
          : [{ id: `inbox/framing-${i}`, text: "framing", options: [title.slice(0, 120), "Autre choix"] }],
    },
  }));
  out.sessions = out.sessions
    .slice(0, 2)
    .map((x) => ({ ...x, project: project.id, title: BACKLOG_TITLES[0] as string }));
  return out;
}

/** The waiting list of the evening summary in the `real` scenario: 12 titles of 200 characters. */
export const REAL_WAITING = BACKLOG_TITLES.map((t) => t.padEnd(200, ".").slice(0, 200));

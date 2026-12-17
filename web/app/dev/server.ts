// Faux daemon pour le développement du front : même contrat que `tmrw-web`, données factices.
// Usage : node dev/server.ts [--scenario default|load|empty|extreme|real] [--latency ms] [--tick ms] [--echo ms] [--clock s]
import { readFileSync } from "node:fs";
import { createServer, type ServerResponse } from "node:http";
import { parseArgs } from "node:util";
import type { Access } from "../src/gen/Access.ts";
import type { AutonomyChoice } from "../src/gen/AutonomyChoice.ts";
import type { Backlog } from "../src/gen/Backlog.ts";
import type { BacklogColumn } from "../src/gen/BacklogColumn.ts";
import type { BacklogCounts } from "../src/gen/BacklogCounts.ts";
import type { BacklogStatus } from "../src/gen/BacklogStatus.ts";
import type { CapacityReport } from "../src/gen/CapacityReport.ts";
import type { Change } from "../src/gen/Change.ts";
import type { ClientError } from "../src/gen/ClientError.ts";
import type { Command } from "../src/gen/Command.ts";
import type { DecidedForYou } from "../src/gen/DecidedForYou.ts";
import type { Delivery } from "../src/gen/Delivery.ts";
import type { Delta } from "../src/gen/Delta.ts";
import type { DetailChange } from "../src/gen/DetailChange.ts";
import type { DetailDelta } from "../src/gen/DetailDelta.ts";
import type { Extensions } from "../src/gen/Extensions.ts";
import type { FirstRunAt } from "../src/gen/FirstRunAt.ts";
import type { HostRoute } from "../src/gen/HostRoute.ts";
import type { ObjectiveDetail } from "../src/gen/ObjectiveDetail.ts";
import type { Pairing } from "../src/gen/Pairing.ts";
import type { PullRequests } from "../src/gen/PullRequests.ts";
import type { Reply } from "../src/gen/Reply.ts";
import type { SessionDetail } from "../src/gen/SessionDetail.ts";
import type { SessionSettings } from "../src/gen/SessionSettings.ts";
import type { SetupReport } from "../src/gen/SetupReport.ts";
import type { Snapshot } from "../src/gen/Snapshot.ts";
import type { SystemReport } from "../src/gen/SystemReport.ts";
import { applyDetailChange } from "../src/sessionState.ts";
import { attachTerminals, files, git, preview, readFile, saveFile, search, tree } from "./code.ts";
import { DISCOVERY, projectFrom, WELCOME } from "./project.ts";
import {
  extra,
  extremize,
  makeDecision,
  makeSession,
  REAL_WAITING,
  type Scenario,
  snapshot,
} from "./scenarios.ts";
import { detailFor, diffPatch, liveScript } from "./session.ts";
import { setSetting, settingsDoc } from "./settings.ts";

const { values } = parseArgs({
  options: {
    scenario: { type: "string", default: "default" },
    latency: { type: "string", default: "0" },
    tick: { type: "string", default: "1000" },
    /** Re-sends every session and decision unchanged every `echo` ms, as the daemon's refreshes do. */
    echo: { type: "string", default: "0" },
    port: { type: "string", default: "8787" },
    /** Brings the first decision with a delay due in this many seconds, to see it settle by itself. */
    due: { type: "string", default: "" },
    /** Makes a route fail: `<route>:<500|404|drop>`, repeatable (`--fail /api/prs:500`). */
    fail: { type: "string", multiple: true, default: [] },
    /** Stops the clock at this Unix time (seconds): every date the daemon gives is the same from one run to the next. */
    clock: { type: "string", default: "" },
  },
});
if (values.clock) {
  const at = Number(values.clock) * 1000;
  const Real = Date;
  globalThis.Date = class extends Real {
    constructor(...args: [number?]) {
      super(args.length ? (args[0] as number) : at);
    }
    static now() {
      return at;
    }
  } as DateConstructor;
}
const latency = Number(values.latency);
/** The payloads besides the snapshot: as they are, or their texts made extreme. */
const shown = <T>(v: T): T => (values.scenario === "extreme" ? extremize(v) : v);
const state: Snapshot = snapshot(values.scenario as Scenario, 1);
const log: Delta[] = [];
const clients = new Set<ServerResponse>();
let next = 1000;
const backlog = JSON.parse(
  readFileSync(new URL("./fixtures/backlog.json", import.meta.url), "utf8"),
) as Backlog;
// In the fixture `updated_at` is an age in seconds, so "done today" stays true whatever the day; a done item went
// to done at its last change.
/** The sheet of an item nobody framed, as the daemon sends it: every field present. */
function emptySheet(): Backlog["items"][number]["sheet"] {
  return {
    goal: null,
    out_of_scope: [],
    assumptions: [],
    verify: null,
    subtasks: [],
    decisions: [],
    review: null,
    review_reason: null,
    budget_tokens: null,
    skills_used: [],
    framed_subtasks: null,
    framed_goal: null,
  };
}
for (const item of backlog.items) {
  item.sheet = { ...emptySheet(), ...item.sheet };
  item.updated_at = Math.floor(Date.now() / 1000) - item.updated_at;
  item.done_at = item.status === "done" ? item.updated_at : null;
  item.fields ??= {};
  item.inferred ??= [];
  item.steps ??= [];
  item.batch ??= [];
  item.after ??= [];
  item.labels ??= [];
}
// The milestones are dated from today (offset in days: start, due) and chained, so the timeline is never empty or stale.
const PLAN: Record<string, [number, number, string[]]> = {
  pay: [-6, 3, []],
  espace: [4, 18, ["pay"]],
  mobile: [20, 34, ["espace"]],
  notif: [8, 22, ["pay"]],
  launch: [36, 46, ["mobile", "notif"]],
};
for (const m of backlog.milestones as (Backlog["milestones"][number] & {
  start?: string;
  after?: string[];
})[]) {
  const [from, to, after] = PLAN[m.id] ?? [0, 14, []];
  const iso = (days: number) => new Date(Date.now() + days * 86_400_000).toISOString().slice(0, 10);
  m.start = iso(from);
  m.due = iso(to);
  m.after = after;
}

// `--scenario load`: hundreds of items over three projects, so the board pages and its counts can be seen at scale.
if (values.scenario === "load") {
  const TITLES = [
    "Pagination par colonne de `/api/backlog`",
    "Routes en anglais et redirections",
    "Gabarit des listes : `ui/Panel` sur dialog",
    "Connecteur Linear",
    "LOD des falaises",
    "Toast unique et cloche",
    "Corrige le parseur SSE Gemini quand un bloc `data:` est coupé entre deux trames",
    "CLAUDE.md dans le préfixe de cache",
    "Hooks PreToolUse délégués à Codex",
    "Shader de l'eau",
    "Borne du contexte par session",
    "Délai des questions à 15 min",
    "Ombres portées du terrain",
    "Supprimer/src/very/long/path/without/any/space/that/should/never/overflow/the/card.rs",
  ];
  const PROJECTS = ["tomorrow-code", "sycode-v1", "lowpoly-engine"];
  const STATUSES: Backlog["items"][number]["status"][] = [
    "todo",
    "todo",
    "todo",
    "proposed",
    "doing",
    "test",
    "blocked",
  ];
  const base = backlog.items[0] as Backlog["items"][number];
  const now = Math.floor(Date.now() / 1000);
  for (let i = 0; i < 640; i++) {
    const done = i % 3 === 0 || i > 420;
    backlog.items.push({
      ...structuredClone(base),
      id: `l${i}`,
      project: PROJECTS[i % PROJECTS.length] as string,
      title: `${TITLES[i % TITLES.length]} (${i})`,
      status: done ? "done" : (STATUSES[i % STATUSES.length] as Backlog["items"][number]["status"]),
      milestone: i % 4 === 0 ? "pay" : null,
      rank: `l${String(i).padStart(4, "0")}`,
      assignee: i % 5 === 0 ? "you" : "agent",
      proof: null,
      links: [],
      updated_at: now - i * 1700,
      fields:
        i % 9 === 0 ? { due: new Date(Date.now() + (i % 30) * 86_400_000).toISOString().slice(0, 10) } : {},
    });
  }
}

/** `GET /api/backlog` as the daemon cuts it: a column (`status`) and a page (`limit`, `cursor`), newest change first. */
function backlogPage(q: URLSearchParams): Backlog {
  const column = (s: BacklogStatus): BacklogColumn =>
    s === "ready" ? "todo" : s === "blocked" ? "doing" : s;
  const p = q.get("p");
  const status = q.get("status");
  const limit = q.get("limit");
  const cursor = q.get("cursor");
  let items = backlog.items.filter((i) => !p || i.project === p);
  const counts: BacklogCounts = { proposed: 0, framing: 0, todo: 0, doing: 0, test: 0, done: 0 };
  for (const i of items) counts[column(i.status)] += 1;
  if (status) items = items.filter((i) => column(i.status) === status);
  const total = items.length;
  let next_cursor: string | null = null;
  if (status || limit || cursor) {
    const key = (i: (typeof items)[number]) =>
      `${String(1e10 - i.updated_at).padStart(11, "0")}\n${i.project}\n${i.id}`;
    items = [...items].sort((a, b) => key(a).localeCompare(key(b)));
    if (cursor) {
      const after = Buffer.from(cursor, "base64url").toString();
      items = items.filter((i) => key(i) > after);
    }
    const n = Math.min(200, Math.max(1, Number(limit) || items.length));
    if (items.length > n) {
      items = items.slice(0, n);
      next_cursor = Buffer.from(key(items[n - 1] as (typeof items)[number])).toString("base64url");
    }
  }
  return { ...backlog, items, total, counts, next_cursor, first_run: firstRun };
}

/** The first launch of a project (`--scenario first-run`): the step it stands at, advanced by the answers. */
const firstRun: FirstRunAt[] =
  values.scenario === "first-run" && state.projects[0]
    ? [{ project: state.projects[0].id, stage: "goal" }]
    : [];
if (values.scenario === "first-run")
  backlog.items = backlog.items.filter((i) => i.project !== state.projects[0]?.id);

function answerFirstRun(cmd: Extract<Command, { cmd: "first_run" }>): void {
  const at = firstRun.find((f) => f.project === cmd.project);
  if (!at) return;
  const a = cmd.answer;
  const propose = (title: string) =>
    backlog.items.push({
      id: `n${next++}`,
      project: cmd.project,
      title,
      status: "proposed",
      milestone: null,
      rank: `z${next}`,
      criteria: [],
      links: [],
      assignee: "agent",
      proof: null,
      updated_at: Math.floor(Date.now() / 1000),
      done_at: null,
      after: [],
      parent: null,
      priority: "normal",
      estimate: null,
      labels: [],
      iteration: null,
      lane: null,
      fields: {},
      inferred: [],
      steps: [],
      spent_micro_usd: 0,
      batch: [],
      sheet: emptySheet(),
    });
  const mine = () => backlog.items.filter((i) => i.project === cmd.project);
  if (a.step === "draft") {
    if (a.goal) propose(a.goal);
    if (mine().length <= 1)
      for (const title of [
        "Une page d'accueil avec tes plantes et un bouton « Boutique »",
        "Des fiches produit avec une grande galerie de photos, le prix, la taille de pot, les besoins en lumière et en arrosage, et un petit mot du producteur",
        "Un panier qui retient ce que tu as choisi",
        "Payer par carte, puis recevoir un e-mail de confirmation",
      ])
        propose(title);
    return;
  }
  if (a.step === "accept") for (const item of mine()) if (item.status === "proposed") item.status = "todo";
  if (a.step === "kind" && a.greenfield) propose("Poser le squelette du projet");
  const order: FirstRunAt["stage"][] = ["goal", "kind", "autonomy"];
  const next_stage = order[order.indexOf(at.stage) + 1];
  if (next_stage) at.stage = next_stage;
  else firstRun.splice(firstRun.indexOf(at), 1);
}

/** The errors the client reported, as the daemon keeps them. */
const clientErrors: ClientError[] = [];

/** The backlog commands on the fixture in memory, with the progress of the milestones kept up to date. */
const removed: Backlog["items"] = [];

function changeBacklog(cmd: Extract<Command, { cmd: `backlog_${string}` }>): void {
  const items = backlog.items;
  if (cmd.cmd === "backlog_create")
    items.push({
      id: `n${next++}`,
      project: cmd.project,
      title: cmd.title,
      status: "todo",
      milestone: cmd.milestone,
      rank: `z${next}`,
      criteria: [],
      links: [],
      assignee: "agent",
      proof: null,
      updated_at: Math.floor(Date.now() / 1000),
      done_at: null,
      after: [],
      parent: null,
      priority: "normal",
      estimate: null,
      labels: [],
      iteration: null,
      lane: null,
      fields: {},
      inferred: [],
      steps: [],
      spent_micro_usd: 0,
      batch: [],
      sheet: emptySheet(),
    });
  if (cmd.cmd === "backlog_restore") {
    const back = removed.find((x) => x.id === cmd.id);
    if (back) items.push(removed.splice(removed.indexOf(back), 1)[0] as (typeof items)[number]);
    return;
  }
  const named =
    cmd.cmd === "backlog_create" ? `n${next - 1}` : cmd.cmd === "backlog_merge" ? cmd.from : cmd.id;
  const item = items.find((x) => x.id === named);
  if (!item) return;
  if (cmd.cmd === "backlog_merge") items.splice(items.indexOf(item), 1);
  if (cmd.cmd === "backlog_remove") removed.push(...items.splice(items.indexOf(item), 1));
  if (cmd.cmd === "backlog_rename") item.title = cmd.title;
  if (cmd.cmd === "backlog_set_fields") {
    Object.assign(item.fields, cmd.set);
    for (const k of cmd.unset) delete item.fields[k];
  }
  if (cmd.cmd === "backlog_set_status") {
    item.status = cmd.status;
    item.updated_at = Math.floor(Date.now() / 1000);
    item.done_at = cmd.status === "done" ? item.updated_at : null;
  }
  // The pilot of the fixture takes the item at once.
  if (cmd.cmd === "backlog_start") item.status = "doing";
  if (cmd.cmd === "backlog_move") {
    const to = cmd.before ?? cmd.after;
    items.splice(items.indexOf(item), 1);
    const at = items.findIndex((x) => x.id === to);
    if (at >= 0) items.splice(cmd.before ? at : at + 1, 0, item);
    else items.push(item);
  }
  for (const m of backlog.milestones) {
    const own = items.filter((x) => x.project === m.project && x.milestone === m.id);
    m.total = own.length;
    m.done = own.filter((x) => x.status === "done").length;
  }
}

function emit(change: Change): void {
  const delta: Delta = { seq: state.seq + 1, change };
  state.seq = delta.seq;
  applyLocal(change);
  log.push(delta);
  if (log.length > 500) log.shift();
  for (const c of clients) c.write(`id: ${delta.seq}\ndata: ${JSON.stringify(delta)}\n\n`);
}

function applyLocal(change: Change): void {
  const upsert = <T extends { id: string }>(list: T[], v: T) => {
    const i = list.findIndex((x) => x.id === v.id);
    if (i < 0) list.push(v);
    else list[i] = v;
  };
  switch (change.op) {
    case "decision_upsert":
      upsert(state.decisions, change.value);
      break;
    case "decision_remove":
      state.decisions = state.decisions.filter((d) => d.id !== change.id);
      break;
    case "session_upsert":
      upsert(state.sessions, change.value);
      break;
    case "session_remove":
      state.sessions = state.sessions.filter((s) => s.id !== change.id);
      break;
    case "objective_upsert":
      upsert(state.objectives, change.value);
      break;
    case "account_upsert":
      upsert(state.accounts, change.value);
      break;
    case "feed_add":
      state.feed.unshift(change.value);
      break;
    case "delivered_add":
      state.delivered.unshift(change.value);
      break;
    case "project_upsert":
      upsert(state.projects, change.value);
      break;
    case "settings_set":
      state.settings = change.value;
      break;
  }
}

const tick = Number(values.tick);
if (tick > 0) {
  setInterval(() => {
    const r = Math.random();
    if (r < 0.7 && state.sessions.length) {
      const s = state.sessions[Math.floor(Math.random() * state.sessions.length)];
      if (s)
        emit({ op: "session_upsert", value: { ...s, status: `étape ${Math.floor(Math.random() * 99)}` } });
    } else if (r < 0.9) emit({ op: "decision_upsert", value: makeDecision(next++) });
    else emit({ op: "session_upsert", value: makeSession(next++) });
  }, tick);
}

const echo = Number(values.echo);
if (echo > 0) {
  setInterval(() => {
    for (const value of [...state.sessions]) emit({ op: "session_upsert", value });
    for (const value of [...state.decisions]) emit({ op: "decision_upsert", value });
  }, echo);
}

const seeded = values.scenario === "default" || values.scenario === "load";
const born = Math.floor(Date.now() / 1000);
/** The tip of the day of each page (`/api/tip`), until it is closed. */
const TIPS: Record<string, string> = { home: "palette", work: "work_panel", sessions: "search" };
let tipClosed = false;

/** What the delay decided for the person, newest first: `/api/summary` field `decided`. */
const decided: DecidedForYou[] = seeded
  ? [
      {
        id: "dec-cache",
        title: "Garder le cache des réponses entre deux sessions ?",
        chosen: "Oui, 24 h",
        at: born - 7 * 60,
        inverse: true,
        by_you: false,
      },
      {
        id: "dec-issue",
        title: "Ouvrir une issue pour le test instable de `tmrw-store` ?",
        chosen: "Ouvrir l'issue",
        at: born - 3 * 3600,
        inverse: false,
        by_you: false,
      },
    ]
  : [];
if (seeded)
  state.decisions.push({
    id: "notice-update",
    kind: "question",
    title: "Nouvelle version",
    context: "",
    impact: 0,
    impact_label: "",
    signal: "good",
    estimate_secs: 0,
    created_at: born - 20 * 60,
    action: "daemon.ok",
    objective: null,
    project: null,
    outside_envelope: false,
    detail: {
      kind: "notice",
      text: "tmrw 0.1.12 est installé : les questions prennent leur recommandation au bout de 15 min.",
      file: null,
      download: null,
    },
  });

const timed = state.decisions.find((d) => d.due_at != null);
if (values.due && timed) timed.due_at = born + Number(values.due);
// The delay applies the recommendation of a question nobody answered, as the daemon does.
setInterval(() => {
  const now = Math.floor(Date.now() / 1000);
  for (const d of state.decisions.filter((x) => x.due_at != null && x.due_at <= now)) {
    emit({ op: "decision_remove", id: d.id });
    decided.unshift({
      id: d.id,
      title: d.title,
      chosen: d.recommended ?? null,
      at: now,
      inverse: true,
      by_you: false,
    });
  }
}, 1000);

const QUESTION = /^(o[uù] en est|qu.est-ce|combien|co[uû]t|montre|pause|where|what|how)/i;

function reply(text: string, project: string | null): Reply {
  if (QUESTION.test(text.trim()))
    return {
      reply: "answer",
      text: `Réponse simulée à : ${text}`,
      actions: [{ label: "Ouvrir", primary: true, command: null }],
    };
  if (!project) return { reply: "ask_project" };
  return { reply: "started", session: "s-new" };
}

// Session detail: one numbered stream per session. The main session ("sse") plays a live turn.
interface DetailStream {
  detail: SessionDetail;
  log: DetailDelta[];
  clients: Set<ServerResponse>;
}
const details = new Map<string, DetailStream>();

function detailStream(id: string): DetailStream | undefined {
  let d = details.get(id);
  if (d) return d;
  const session = state.sessions.find((x) => x.id === id);
  if (!session) return undefined;
  d = { detail: shown(detailFor(session)), log: [], clients: new Set() };
  details.set(id, d);
  if (id === "sse") for (const { at, change } of liveScript()) setTimeout(() => pushDetail(d, change), at);
  return d;
}

function pushDetail(stream: DetailStream, change: DetailChange): void {
  const delta: DetailDelta = { seq: stream.detail.seq + 1, change };
  applyDetailChange(stream.detail, change);
  stream.detail.seq = delta.seq;
  stream.log.push(delta);
  for (const c of stream.clients) c.write(`id: ${delta.seq}\ndata: ${JSON.stringify(delta)}\n\n`);
}

const revoked = new Set<string>();
const forgotten = new Set<string>();
const sandbox = { mode: "auto_allow", strict: false, excluded: ["docker:*"] } as {
  mode: "auto_allow" | "regular" | "off";
  strict: boolean;
  excluded: string[];
};

/** What the folder of a session sets: the sandbox as `/system` reports it, rules, hooks and memory files. */
function sessionSettings(): SessionSettings {
  return {
    sandbox: {
      ...sandbox,
      bwrap: "/usr/bin/bwrap",
      unix_sockets: false,
      namespaces: "working",
      reason: null,
    },
    rules: [
      { behavior: "allow", rule: "Bash(cargo test:*)", origin: "~/.claude/settings.json" },
      { behavior: "allow", rule: "Read(~/Workspace/**)", origin: "~/.claude/settings.json" },
      { behavior: "allow", rule: "Bash(git status)", origin: ".claude/settings.json" },
      { behavior: "ask", rule: "Bash(git push:*)", origin: ".claude/settings.json" },
      { behavior: "deny", rule: "Read(.env)", origin: ".claude/settings.json" },
      { behavior: "deny", rule: "Bash(rm -rf:*)", origin: "~/.claude/settings.json" },
    ],
    directories: ["~/Workspace/tomorrow-code", "~/Workspace/shared-fixtures"],
    hooks: [
      {
        event: "PreToolUse",
        matcher: "Bash",
        handler: "command: ~/.claude/hooks/guard.sh",
        source: "user",
        file: "~/.claude/settings.json",
      },
      {
        event: "PostToolUse",
        matcher: "Edit|Write",
        handler: "command: biome check --write",
        source: "project",
        file: ".claude/settings.json",
      },
      {
        event: "Stop",
        matcher: "*",
        handler: "command: ./notify.sh",
        source: "local",
        file: ".claude/settings.local.json",
      },
    ],
    memory: [
      {
        scope: "User",
        path: "~/.claude/CLAUDE.md",
        text: "# Préférences\n\n- Réponses courtes.\n- Pas d'emojis.",
      },
      {
        scope: "Project",
        path: "CLAUDE.md",
        text: "# tmrw\n\nHarnais d'agent de code en Rust.\n\n## Commandes\n\n```sh\ncargo check -p <crate>\n```",
      },
      { scope: "Local", path: "CLAUDE.local.md", text: null },
    ],
    auto_memory: "~/.tmrw/memory/tomorrow-code",
  };
}

/** A stand-in for the QR code the daemon draws: deterministic noise with the three corner marks. */
function fakeQr(): string {
  const n = 25;
  let seed = 7;
  const rnd = () => (seed = (seed * 9301 + 49297) % 233280) / 233280;
  const finder = (x: number, y: number) => (x < 7 && y < 7) || (x >= n - 7 && y < 7) || (x < 7 && y >= n - 7);
  let cells = "";
  for (let y = 0; y < n; y++)
    for (let x = 0; x < n; x++)
      if (!finder(x, y) && rnd() > 0.52) cells += `<rect x="${x}" y="${y}" width="1" height="1"/>`;
  const f = (x: number, y: number) =>
    `<rect x="${x}" y="${y}" width="7" height="7"/><rect x="${x + 1}" y="${y + 1}" width="5" height="5" fill="#fff"/><rect x="${x + 2}" y="${y + 2}" width="3" height="3"/>`;
  return `<svg viewBox="0 0 ${n} ${n}" shape-rendering="crispEdges" fill="#09090b">${f(0, 0)}${f(n - 7, 0)}${f(0, n - 7)}${cells}</svg>`;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** The routes made to fail, by path: a 500, a 404, or `drop` (the connection is cut without a reply). */
const failing = new Map<string, "500" | "404" | "drop">();
/** The routes the client called since the last change of `failing`. */
const hit = new Set<string>();
function setFailing(specs: string[]): void {
  failing.clear();
  hit.clear();
  for (const spec of specs.filter(Boolean)) {
    const at = spec.lastIndexOf(":");
    const mode = spec.slice(at + 1);
    if (at < 0 || !["500", "404", "drop"].includes(mode))
      throw new Error(`--fail ${spec}: <route>:<500|404|drop>`);
    failing.set(spec.slice(0, at), mode as "500" | "404" | "drop");
  }
}
setFailing(values.fail ?? []);

const server = createServer(async (req, res) => {
  if (latency) await sleep(latency);
  const url = new URL(req.url ?? "/", "http://x");
  if (!url.pathname.startsWith("/api/__dev/")) hit.add(url.pathname);
  const mode = failing.get(url.pathname);
  if (mode) {
    if (mode === "drop") req.socket.destroy();
    else {
      res.statusCode = Number(mode);
      res.end();
    }
    return;
  }
  if (url.pathname === "/api/__dev/fail") {
    // The bench changes the failing routes without restarting: `?spec=<route>:<mode>`, empty to restore.
    setFailing([url.searchParams.get("spec") ?? ""]);
    res.end("ok");
  } else if (url.pathname === "/api/__dev/backlog") {
    // A change made behind the page, as the pilot writes an item: `?id=<item>&title=<new title>`, pushed live.
    const item = backlog.items.find((i: { id: string }) => i.id === url.searchParams.get("id"));
    if (item) item.title = url.searchParams.get("title") ?? item.title;
    emit({ op: "backlog_changed" });
    res.end(item ? "ok" : "no such item");
  } else if (url.pathname === "/api/__dev/decision") {
    // A decision the daemon files behind the page: `?title=<title>`, pushed live.
    emit({
      op: "decision_upsert",
      value: { ...makeDecision(next++), title: url.searchParams.get("title") ?? "" },
    });
    res.end("ok");
  } else if (url.pathname === "/api/__dev/hits") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify([...hit]));
  } else if (url.pathname === "/api/snapshot") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(state));
  } else if (url.pathname === "/api/objective") {
    const o = state.objectives.find((x) => x.id === url.searchParams.get("id"));
    if (!o) {
      res.statusCode = 404;
      res.end();
      return;
    }
    const tickets = extra.tickets.filter((t) => t.objective === o.id);
    const detail: ObjectiveDetail = {
      objective: o,
      levers: o.health === "at_risk" ? (extra.levers[o.id] ?? []) : [],
      tickets: shown(tickets),
      more_done: Math.max(0, o.done - tickets.filter((t) => t.state === "done").length),
      feed: state.feed.filter((f) => f.objective === o.id),
    };
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(detail));
  } else if (url.pathname === "/api/bilan" || url.pathname === "/api/history") {
    const j = JSON.parse(readFileSync(new URL("./fixtures/journal.json", import.meta.url), "utf8"));
    const t = Math.floor(Date.now() / 1000);
    res.setHeader("content-type", "application/json");
    if (url.pathname === "/api/bilan") {
      const b = j.bilan[url.searchParams.get("period") ?? "week"] ?? j.bilan.week;
      res.end(
        JSON.stringify({
          ...b,
          from: t + b.from,
          to: t + b.to,
          projects: j.projects,
          delivered: j.delivered.map((d: { at: number }) => ({ ...d, at: t + d.at })),
          stuck: j.stuck,
          drift: j.drift,
        }),
      );
    } else {
      const q = (url.searchParams.get("q") ?? "").toLowerCase();
      const stateFilter = url.searchParams.get("state") ?? "";
      const repo = url.searchParams.get("repo") ?? "";
      const day0 = new Date().setHours(0, 0, 0, 0) / 1000;
      const days = j.history
        .map((d: { day: number; items: Record<string, unknown>[] }) => ({
          day: day0 + d.day,
          items: d.items
            .filter(
              (i) =>
                (!stateFilter || i.state === stateFilter) &&
                (!repo || i.project === repo) &&
                (!q || `${i.title} ${i.result}`.toLowerCase().includes(q)),
            )
            .map((i) => ({ ...i, at: t + (i.at as number) })),
        }))
        .filter((d: { items: unknown[] }) => d.items.length > 0);
      const hits =
        q.trim().length > 2
          ? j.journal
              .filter((h: { text: string }) => h.text.toLowerCase().includes(q.trim()))
              .map((h: { at: number }) => ({ ...h, at: t + h.at }))
          : [];
      res.end(JSON.stringify({ days, hits }));
    }
  } else if (url.pathname === "/api/prs") {
    const prs = JSON.parse(
      readFileSync(new URL("./fixtures/prs.json", import.meta.url), "utf8"),
    ) as PullRequests;
    const t = Math.floor(Date.now() / 1000);
    prs.items = prs.items.map((p) => ({ ...p, created_at: t + p.created_at }));
    prs.auto_merge = prs.auto_merge.map((a) => ({ ...a, since: t + a.since }));
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(shown(prs)));
  } else if (url.pathname === "/api/backlog/proof") {
    res.setHeader("content-type", "image/svg+xml");
    res.end(
      '<svg xmlns="http://www.w3.org/2000/svg" width="390" height="260"><rect width="390" height="260" fill="#888"/></svg>',
    );
  } else if (url.pathname === "/api/delivery") {
    const del = JSON.parse(
      readFileSync(new URL("./fixtures/delivery.json", import.meta.url), "utf8"),
    ) as Delivery;
    const t = Math.floor(Date.now() / 1000);
    del.waiting_since = del.waiting_since === null ? null : t + del.waiting_since;
    del.timeline = del.timeline.map((e) => ({ ...e, at: t + e.at }));
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(shown(del)));
  } else if (url.pathname === "/api/setup") {
    const p = url.searchParams.get("p") ?? "";
    const report: SetupReport = {
      project: p,
      stack: p === state.projects[0]?.id ? ["rust", "node"] : [],
      questions: [
        { id: "autonomy", evidence: [], options: ["validate_deliveries", "validate_all", "autopilot"] },
        {
          id: "tracker",
          evidence: [{ kind: "tickets", value: "178", place: "docs/backlog.md" }],
          options: ["import", "keep"],
        },
        {
          id: "checks",
          evidence: [{ kind: "ci", value: "", place: ".github/workflows" }],
          options: ["require", "free"],
        },
      ],
      git: { identity_missing: false, has_origin: true, can_publish: false },
      done: false,
    };
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(report));
  } else if (url.pathname === "/api/extensions") {
    const raw = JSON.parse(
      readFileSync(new URL("./fixtures/extensions.json", import.meta.url), "utf8"),
    ) as Extensions & { off: Record<string, string[]> };
    const p = url.searchParams.get("p") ?? "";
    const mine = (x: { scope: string }) =>
      x.scope === "user" || x.scope.startsWith("plugin:") || (p !== "" && x.scope === p);
    const off = new Set(raw.off[p] ?? []);
    const items = raw.items.filter(mine).map((x) => ({ ...x, enabled: !off.has(x.name) }));
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify({ items, suggestion: p === "tomorrow-code" ? raw.suggestion : null }));
  } else if (url.pathname === "/api/settings") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(settingsDoc(state, url.searchParams.get("scope") ?? "global")));
  } else if (url.pathname === "/api/system") {
    const sys = JSON.parse(
      readFileSync(new URL("./fixtures/system.json", import.meta.url), "utf8"),
    ) as SystemReport;
    const t = Math.floor(Date.now() / 1000);
    sys.devices = sys.devices.filter((d) => !revoked.has(d.name)).map((d) => ({ ...d, seen: t + d.seen }));
    sys.hosts = sys.hosts
      .filter((h) => !forgotten.has(h.host))
      .map((h) => ({ ...h, last_seen: h.last_seen === null ? null : t + h.last_seen }));
    sys.audit = sys.audit.map((a) => ({ ...a, at: t + a.at }));
    if (sys.sandbox) sys.sandbox = { ...sys.sandbox, ...sandbox };
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(sys));
  } else if (url.pathname === "/api/pairing") {
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        code: "483920",
        expires_at: Math.floor(Date.now() / 1000) + 299,
        qr_svg: fakeQr(),
        link: "https://box.tail1.ts.net/pair#483920",
      } satisfies Pairing),
    );
  } else if (url.pathname === "/api/client-errors") {
    if (req.method === "POST") {
      let body = "";
      req.on("data", (c) => (body += c));
      req.on("end", () => {
        const r = JSON.parse(body) as Pick<ClientError, "message" | "stack" | "page">;
        const seen = clientErrors.find((e) => e.message === r.message && e.page === r.page);
        if (seen) {
          seen.count++;
          seen.last_at = Math.floor(Date.now() / 1000);
        } else
          clientErrors.unshift({ ...r, version: "dev", count: 1, last_at: Math.floor(Date.now() / 1000) });
        res.statusCode = 204;
        res.end();
      });
    } else {
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify(clientErrors));
    }
  } else if (url.pathname === "/api/backlog/metrics") {
    const day = (back: number) => new Date(Date.now() - back * 86_400_000).toISOString().slice(0, 10);
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        done: 3,
        total: 6,
        burnup: Array.from({ length: 30 }, (_, i) => ({
          day: day(29 - i),
          done: Math.min(3, Math.floor(i / 9)),
          total: 6,
        })),
        velocity: [0, 1, 0, 1, 2, 1, 1, 2].map((done, i) => ({ week: day((8 - i) * 7), done })),
        per_week: 1.3,
        cycle_median_secs: 172_800,
        cycle_p85_secs: 432_000,
        forecast: day(-14),
        by_status: [],
      }),
    );
  } else if (url.pathname === "/api/backlog") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(backlogPage(url.searchParams)));
  } else if (url.pathname === "/api/autonomy") {
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        project: url.searchParams.get("p") ?? "",
        level: "validate_deliveries",
        chosen: true,
        pilot: "always",
        stop: null,
        memory: values.scenario === "load" ? { free_mb: 2150, need_mb: 6600 } : null,
        settings: [
          { key: "permissions", value: "balanced", source: "level", chosen: null },
          { key: "merge", value: "held", source: "level", chosen: null },
          { key: "guard", value: "safe", source: "level", chosen: null },
          { key: "concurrency", value: "2", source: "default", chosen: null },
        ],
        git: {
          identity_missing: values.scenario === "extreme",
          has_origin: values.scenario !== "extreme",
          can_publish: true,
        },
      }),
    );
  } else if (url.pathname === "/api/compat") {
    const p = url.searchParams.get("p") ?? "";
    const found = values.scenario !== "empty";
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        project: p,
        items: [
          ...(found
            ? [
                { thing: "instructions", state: "applied", files: [`${p}/CLAUDE.md`, "~/.claude/CLAUDE.md"] },
                {
                  thing: "settings",
                  state: "applied",
                  files: [`${p}/.claude/settings.json`, "~/.claude/settings.json"],
                },
                { thing: "hooks", state: "applied", files: ["~/.claude/settings.json"] },
                { thing: "permissions", state: "different", files: [`${p}/.claude/settings.json`] },
                { thing: "mcp", state: "applied", files: [`${p}/.mcp.json`] },
                { thing: "skills", state: "applied", files: ["~/.claude/skills"] },
                { thing: "agents", state: "applied", files: [`${p}/.claude/agents`] },
                { thing: "login", state: "applied", files: ["~/.claude/.credentials.json"] },
                { thing: "global", state: "applied", files: ["~/.claude.json"] },
                { thing: "language", state: "applied", files: ["~/.claude/settings.json"] },
                { thing: "status_line", state: "applied", files: ["~/.claude/settings.json"] },
                {
                  thing: "memory",
                  state: "equivalent",
                  files: ["~/.claude/projects/-demo/memory/MEMORY.md"],
                },
                { thing: "sessions", state: "applied", files: ["~/.claude/projects/-demo"] },
              ]
            : []),
          { thing: "cloud", state: "unsupported", files: [] },
        ],
      }),
    );
  } else if (url.pathname === "/api/projects") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify({ projects: [], groups: [], proposals: [] }));
  } else if (url.pathname === "/api/starters") {
    const all = JSON.parse(readFileSync(new URL("./fixtures/starters.json", import.meta.url), "utf8")) as {
      project: string;
    }[];
    const p = url.searchParams.get("p") ?? "";
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(p ? all.filter((x) => x.project === p) : all));
  } else if (url.pathname === "/api/upload" && req.method === "POST") {
    let size = 0;
    for await (const chunk of req) size += (chunk as Buffer).length;
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify({ id: `att-${Date.now().toString(36)}-${size}` }));
  } else if (url.pathname === "/api/discover" || url.pathname === "/api/welcome") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(url.pathname === "/api/welcome" ? WELCOME : DISCOVERY));
  } else if (url.pathname === "/api/tree") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(tree(url.searchParams.get("dir") ?? "")));
  } else if (url.pathname === "/api/file") {
    try {
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify(readFile(url.searchParams.get("path") ?? "")));
    } catch {
      res.statusCode = 404;
      res.end();
    }
  } else if (url.pathname === "/api/preview") {
    try {
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify(preview(url.searchParams.get("path") ?? "")));
    } catch {
      res.statusCode = 404;
      res.end();
    }
  } else if (url.pathname === "/api/files") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(files()));
  } else if (url.pathname === "/api/search") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(search(url.searchParams.get("q") ?? "")));
  } else if (url.pathname === "/api/git") {
    const p = url.searchParams.get("p") ?? "";
    const sess = state.sessions
      .filter((x) => x.project === p && x.state !== "queued")
      .slice(0, 4)
      .map((x) => ({ session: x.id, branch: x.branch, title: x.title, state: x.state }));
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(git(sess)));
  } else if (url.pathname === "/api/whats-new") {
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        version: "0.1.14",
        versions: [
          {
            version: "0.1.14",
            fr: [
              "Le web a une nouvelle interface : une barre latérale, un accueil plus simple, un panneau à droite pour le détail.",
              "Une question restée sans réponse prend l'option recommandée au bout de 15 min ; la cloche te permet d'annuler.",
              "Chaque session démarre en direct, comme dans Claude Code.",
            ],
            en: [
              "The web has a new interface: a sidebar, a simpler home, a panel on the right for the details.",
              "A question left unanswered takes the recommended option after 15 min; the bell lets you undo it.",
              "Every session starts direct, as in Claude Code.",
            ],
          },
          {
            version: "0.1.0",
            fr: ["Après une mise à jour, tmrw te dit ce qui change ; `/release-notes` le redonne."],
            en: ["After an update, tmrw tells you what changed; `/release-notes` shows it again."],
          },
        ],
      }),
    );
  } else if (url.pathname === "/api/summary") {
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        delivered: 0,
        first_try: 0,
        median_delay_secs: null,
        idle_secs: 0,
        cost_cents: 0,
        models: [],
        whats_new: [],
        conflicts: [],
        in_progress: [],
        waiting: values.scenario === "real" ? REAL_WAITING : [],
        decided,
        saved_secs: 0,
        at: null,
      }),
    );
  } else if (url.pathname === "/api/tip") {
    const id = tipClosed ? undefined : TIPS[url.searchParams.get("place") ?? ""];
    if (id) {
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify({ id }));
    } else {
      res.statusCode = 204;
      res.end();
    }
  } else if (url.pathname === "/api/tip/close") {
    tipClosed = true;
    res.statusCode = 204;
    res.end();
  } else if (url.pathname === "/api/summary/undo") {
    let body = "";
    for await (const chunk of req) body += chunk;
    const { id } = JSON.parse(body) as { id: string };
    const at = decided.findIndex((d) => d.id === id);
    if (at >= 0) decided.splice(at, 1);
    res.statusCode = 204;
    res.end();
  } else if (url.pathname.startsWith("/api/summary/")) {
    res.statusCode = 204;
    res.end();
  } else if (url.pathname === "/api/capacity") {
    const report = JSON.parse(
      readFileSync(new URL("./fixtures/capacity.json", import.meta.url), "utf8"),
    ) as CapacityReport;
    const t = Math.floor(Date.now() / 1000);
    report.days = report.days.map((d) => ({ ...d, day: t + d.day }));
    report.full_at = report.full_at === null ? null : t + report.full_at;
    report.accounts = report.accounts.map((a) => ({
      ...a,
      resets_at: a.resets_at === null ? null : t + a.resets_at,
    }));
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(report));
  } else if (url.pathname === "/api/tickets") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(shown(extra.tickets)));
  } else if (url.pathname === "/api/session") {
    const stream = detailStream(url.searchParams.get("id") ?? "");
    if (!stream) {
      res.statusCode = 404;
      res.end();
      return;
    }
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(stream.detail));
  } else if (url.pathname === "/api/session/settings") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify(sessionSettings()));
  } else if (url.pathname === "/api/session/app") {
    // "Show me": a session that runs a command serves its app.
    const runs = detailStream(url.searchParams.get("id") ?? "")?.detail.tasks.some(
      (x) => x.kind === "command" && x.ended_at === null,
    );
    if (!runs) {
      res.statusCode = 204;
      res.end();
      return;
    }
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify({ url: "http://localhost:5173/" }));
  } else if (url.pathname === "/api/session/task") {
    // The tail of a background command's output, longer at each read while it runs.
    const task = detailStream(url.searchParams.get("id") ?? "")?.detail.tasks.find(
      (x) => x.id === url.searchParams.get("task") && x.output,
    );
    if (!task) {
      res.statusCode = 404;
      res.end();
      return;
    }
    const ran = (task.ended_at ?? Math.floor(Date.now() / 1000)) - task.started_at;
    const lines = Array.from({ length: Math.min(200, ran) }, (_, i) => `test suite::case_${i} ... ok`);
    res.setHeader("content-type", "text/plain; charset=utf-8");
    res.end(task.ended_at === null ? lines.join("\n") : `${lines.join("\n")}\n${task.report}`);
  } else if (url.pathname === "/api/session/events") {
    const stream = detailStream(url.searchParams.get("id") ?? "");
    if (!stream) {
      res.statusCode = 404;
      res.end();
      return;
    }
    const since = Number(url.searchParams.get("since") ?? stream.detail.seq);
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    res.write(": open\n\n");
    for (const d of stream.log) if (d.seq > since) res.write(`id: ${d.seq}\ndata: ${JSON.stringify(d)}\n\n`);
    stream.clients.add(res);
    req.on("close", () => stream.clients.delete(res));
  } else if (url.pathname === "/api/events") {
    const since = Number(url.searchParams.get("since") ?? req.headers["last-event-id"] ?? state.seq);
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    res.write(": open\n\n");
    for (const d of log) if (d.seq > since) res.write(`id: ${d.seq}\ndata: ${JSON.stringify(d)}\n\n`);
    clients.add(res);
    req.on("close", () => clients.delete(res));
  } else if (url.pathname === "/api/commands" && req.method === "POST") {
    let body = "";
    for await (const chunk of req) body += chunk;
    const cmd = JSON.parse(body) as Command;
    if (cmd.cmd === "session" && cmd.command.type === "enqueue") {
      const { text, after_turn } = cmd.command;
      const stream = detailStream(cmd.session);
      if (stream && after_turn)
        pushDetail(stream, {
          op: "queued_set",
          queued: [...stream.detail.queued, { id: stream.detail.seq + 1, text, after_turn }],
        });
    }
    if (cmd.cmd === "session" && cmd.command.type === "diff") {
      const { scope } = cmd.command;
      const stream = detailStream(cmd.session);
      if (stream) pushDetail(stream, { op: "diff_set", diff: { scope, patch: diffPatch(scope) } });
    }
    if (
      cmd.cmd === "backlog_create" ||
      cmd.cmd === "backlog_set_status" ||
      cmd.cmd === "backlog_start" ||
      cmd.cmd === "backlog_move" ||
      cmd.cmd === "backlog_merge" ||
      cmd.cmd === "backlog_remove" ||
      cmd.cmd === "backlog_restore" ||
      cmd.cmd === "backlog_rename" ||
      cmd.cmd === "backlog_set_fields"
    )
      changeBacklog(cmd);
    if (cmd.cmd === "first_run") answerFirstRun(cmd);
    if (cmd.cmd === "save_file") saveFile(cmd.path, cmd.text);
    if (cmd.cmd === "add_project")
      emit({ op: "project_upsert", value: projectFrom(cmd.host, cmd.project, state.projects) });
    if (cmd.cmd === "revoke_device") revoked.add(cmd.name);
    if (cmd.cmd === "forget_host") forgotten.add(cmd.host);
    if (cmd.cmd === "set_sandbox_mode") sandbox.mode = cmd.mode;
    if (cmd.cmd === "set_sandbox_strict") sandbox.strict = cmd.strict;
    if (cmd.cmd === "exclude_sandbox_command" && !sandbox.excluded.includes(cmd.pattern))
      sandbox.excluded.push(cmd.pattern);
    if (cmd.cmd === "set_setting") {
      setSetting(cmd.scope, cmd.key, cmd.value);
      const p = state.projects.find((x) => x.id === cmd.scope);
      if (p && cmd.key === "level" && cmd.value.t === "text")
        emit({ op: "project_upsert", value: { ...p, level: cmd.value.v as AutonomyChoice } });
    }
    if (cmd.cmd === "reset_setting") setSetting(cmd.scope, cmd.key, null);
    if (cmd.cmd === "connect_source") {
      const p = state.projects.find((x) => x.id === cmd.project);
      if (p)
        emit({
          op: "project_upsert",
          value: { ...p, ticket_source: cmd.source, tickets: cmd.source === "none" ? 0 : 6 },
        });
    }
    if (cmd.cmd === "resolve_decision" || cmd.cmd === "snooze_decision")
      emit({ op: "decision_remove", id: cmd.id });
    else if (["pause_session", "resume_session", "start_now", "retry", "move_up"].includes(cmd.cmd)) {
      const id = (cmd as { id: string }).id;
      const x = state.sessions.find((v) => v.id === id);
      const next = {
        pause_session: "paused",
        resume_session: "working",
        start_now: "working",
        retry: "working",
      } as const;
      if (x && cmd.cmd !== "move_up")
        emit({ op: "session_upsert", value: { ...x, state: next[cmd.cmd as keyof typeof next] } });
    } else if (cmd.cmd === "set_autopilot_global")
      emit({ op: "settings_set", value: { ...state.settings, autopilot: cmd.enabled } });
    else if (cmd.cmd === "set_auto_switch")
      emit({ op: "settings_set", value: { ...state.settings, auto_switch: cmd.enabled } });
    else if (cmd.cmd === "set_autopilot") {
      const o = state.objectives.find((x) => x.id === cmd.objective);
      if (o) emit({ op: "objective_upsert", value: { ...o, autopilot: cmd.mode } });
    }
    res.statusCode = 204;
    res.end();
  } else if (url.pathname === "/api/v1/account") {
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify([
        { name: "perso", provider: "anthropic", method: "oauth", source: "~/.tmrw/accounts/perso.json" },
        { name: "pro", provider: "anthropic", method: "oauth", source: "~/.tmrw/accounts/pro.json" },
        { name: "openai", provider: "openai", method: "api_key", source: "OPENAI_API_KEY" },
      ]),
    );
  } else if (url.pathname === "/api/artifacts") {
    const at = Date.now();
    const page = (id: string, title: string, kind: string, version: number, ago: number) => ({
      id,
      link: `https://tmrw.example/a/${id}`,
      version,
      title,
      kind,
      at_ms: at - ago * 60_000,
    });
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify([
        page("a1", "Bilan de la semaine : flux SSE et Router", "report", 3, 12),
        page("a2", "Comparatif des décodeurs SSE", "html", 1, 190),
        page("a3", "Plan de la phase 4", "markdown", 2, 2900),
      ]),
    );
  } else if (url.pathname === "/api/v1/mcp") {
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify([{ name: "github", status: "connected" }]));
  } else if (/^\/api\/v1\/mcp\/[^/]+\/(connect|disconnect)$/.test(url.pathname) && req.method === "POST") {
    res.statusCode = 204;
    res.end();
  } else if (url.pathname === "/api/access") {
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        state: "not_served",
        url: null,
        qr_svg: null,
        serve_command: "tailscale serve --bg 7777",
        ssh_command: "ssh -L 7777:127.0.0.1:7777 host",
        install_url: "https://tailscale.com/download",
        funnel: false,
        activation_url: null,
      } satisfies Access),
    );
  } else if (url.pathname === "/api/route") {
    res.setHeader("content-type", "application/json");
    res.end(
      JSON.stringify({
        host: "local",
        why: "most free places",
        places: [{ host: "local", online: true, free: 4 }],
      } satisfies HostRoute),
    );
  } else if (url.pathname === "/api/statusline") {
    // No `statusLine` command in the user's settings: no content.
    res.statusCode = 204;
    res.end();
  } else if (url.pathname === "/api/__dev/drop") {
    for (const c of clients) c.end();
    res.end("dropped");
  } else {
    res.statusCode = 404;
    res.end();
  }
});
attachTerminals(server);
server.listen(Number(values.port), "127.0.0.1", () =>
  console.log(`faux daemon sur http://127.0.0.1:${values.port} (${values.scenario})`),
);

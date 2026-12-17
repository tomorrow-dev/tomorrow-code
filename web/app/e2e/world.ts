// La machine jetable des bancs contre le vrai daemon : un HOME et des XDG à elle, un projet git, le daemon `tmrw`
// construit avec le front (`--features web`) et un modèle scripté derrière un endpoint Chat Completions local (rien ne
// sort de la machine), comme `crates/tmrw/tests/pilot_world`. Les réponses du modèle arrivent en morceaux espacés :
// le flux se voit dans la page.
import { type ChildProcess, execFile, execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { freePort, sleep } from "./cdp.ts";

/** The models of the endpoint: the session starts on the first, the page switches to the second. */
export const MODELS = ["mock/gpt-5.2", "mock/gpt-5.6-sol"] as const;

/** What a million tokens cost, in dollars, for each model of the endpoint (`gpt_prices` of tmrw-provider). */
export const PRICES: Record<string, { input: number; output: number }> = {
  "gpt-5.2": { input: 1.75, output: 14 },
  "gpt-5.6-sol": { input: 4, output: 20 },
};

/** The tokens the model reports for the context of every request. */
const PROMPT_TOKENS = 100;

/** A request the model received: the model asked, the last thing the person said and the tokens it reported. */
export interface Asked {
  model: string;
  prompt: string;
  /** The tokens of the answer, as reported (`cout:N` of the prompt, else 20). */
  completion: number;
}

/** What a request cost, in dollars, at the price of its model (nothing for a model without a price). */
export function costOf(asked: Asked): number {
  const price = PRICES[asked.model];
  return price ? (PROMPT_TOKENS * price.input + asked.completion * price.output) / 1e6 : 0;
}

/** The token count `cout:N` of a prompt asks the model to report for its answer. */
const completionOf = (prompt: string) => Number(/cout:(\d+)/.exec(prompt)?.[1] ?? 20);

/** What the model answers to `prompt`: `lignes:N` asks N lines, `lent:MS` a piece every MS ms. */
function script(prompt: string): { pieces: string[]; every: number } {
  const lines = Number(/lignes:(\d+)/.exec(prompt)?.[1] ?? 3);
  const every = Number(/lent:(\d+)/.exec(prompt)?.[1] ?? 60);
  const tag = /\b(m\d+)\b/.exec(prompt)?.[1] ?? "réponse";
  const pieces = [`Réponse ${tag}.\n\n`];
  for (let i = 1; i <= lines; i++)
    pieces.push(`Ligne ${i} de ${tag}, `, `assez longue pour remplir l'écran.\n\n`);
  pieces.push(`Fin ${tag}.`);
  return { pieces, every };
}

const textOf = (content: unknown): string =>
  typeof content === "string"
    ? content
    : Array.isArray(content)
      ? content.map((part) => (part as { text?: string }).text ?? "").join("")
      : "";

async function body(req: IncomingMessage): Promise<Record<string, any>> {
  const chunks: Buffer[] = [];
  for await (const chunk of req) chunks.push(chunk as Buffer);
  try {
    return JSON.parse(Buffer.concat(chunks).toString("utf8"));
  } catch {
    return {};
  }
}

/** The quota windows the Anthropic route reports, as fractions of 1. */
export const QUOTA = { fiveHour: 0.3, sevenDay: 0.42 };

/** A reply of the Anthropic Messages API, in one piece, with the quota headers of a subscription. */
function anthropic(res: ServerResponse): void {
  const reset = (seconds: number) => String(Math.floor(Date.now() / 1000) + seconds);
  res.writeHead(200, {
    "content-type": "text/event-stream",
    "cache-control": "no-cache",
    "anthropic-ratelimit-unified-status": "allowed",
    "anthropic-ratelimit-unified-5h-status": "allowed",
    "anthropic-ratelimit-unified-5h-utilization": String(QUOTA.fiveHour),
    "anthropic-ratelimit-unified-5h-reset": reset(3 * 3600),
    "anthropic-ratelimit-unified-7d-status": "allowed",
    "anthropic-ratelimit-unified-7d-utilization": String(QUOTA.sevenDay),
    "anthropic-ratelimit-unified-7d-reset": reset(3 * 86400),
  });
  const events: [string, object][] = [
    [
      "message_start",
      {
        type: "message_start",
        message: {
          id: "msg_1",
          type: "message",
          role: "assistant",
          model: "claude-sonnet-4-5",
          content: [],
          stop_reason: null,
          usage: { input_tokens: 1, output_tokens: 1 },
        },
      },
    ],
    [
      "content_block_start",
      { type: "content_block_start", index: 0, content_block: { type: "text", text: "" } },
    ],
    [
      "content_block_delta",
      { type: "content_block_delta", index: 0, delta: { type: "text_delta", text: "Fin m9." } },
    ],
    ["content_block_stop", { type: "content_block_stop", index: 0 }],
    [
      "message_delta",
      {
        type: "message_delta",
        delta: { stop_reason: "end_turn", stop_sequence: null },
        usage: { output_tokens: 3 },
      },
    ],
    ["message_stop", { type: "message_stop" }],
  ];
  res.end(events.map(([name, data]) => `event: ${name}\ndata: ${JSON.stringify(data)}\n\n`).join(""));
}

/** The model: streams its answer piece by piece, logs every request. */
async function startModel(asked: Asked[]): Promise<{ server: Server; url: string; origin: string }> {
  const server = createServer(async (req, res) => {
    if (req.method !== "POST") {
      res.writeHead(200, { "content-type": "application/json" });
      res.end(
        JSON.stringify({
          object: "list",
          data: MODELS.map((m) => ({ id: m.split("/")[1], object: "model" })),
        }),
      );
      return;
    }
    const request = await body(req);
    if (req.url?.startsWith("/v1/messages")) return anthropic(res);
    const messages: { role: string; content: unknown }[] = request.messages ?? [];
    const user = messages.filter((m) => m.role === "user").at(-1);
    // What the person wrote: the reminders the harness adds around it say `agent` and mention tools too.
    const prompt = textOf(user?.content)
      .replace(/<system-reminder>[\s\S]*?<\/system-reminder>/g, "")
      .trim();
    asked.push({ model: String(request.model ?? ""), prompt, completion: completionOf(prompt) });
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    const finish = () => {
      const completion = completionOf(prompt);
      res.write(
        `data: ${JSON.stringify({
          id: "mock",
          object: "chat.completion.chunk",
          model: request.model,
          choices: [],
          usage: {
            prompt_tokens: PROMPT_TOKENS,
            completion_tokens: completion,
            total_tokens: PROMPT_TOKENS + completion,
          },
        })}\n\n`,
      );
      res.end("data: [DONE]\n\n");
    };
    const send = (delta: object, finish: string | null = null) =>
      res.write(
        `data: ${JSON.stringify({
          id: "mock",
          object: "chat.completion.chunk",
          model: request.model,
          choices: [{ index: 0, delta, finish_reason: finish }],
        })}\n\n`,
      );
    // `agent`: the first request calls the `Task` tool for a subagent (prompt `m8`), the one after its result ends the turn.
    if (/\bagent\b/.test(prompt) && !messages.some((m) => m.role === "tool")) {
      send({
        role: "assistant",
        tool_calls: [
          {
            index: 0,
            id: "call_0",
            type: "function",
            function: {
              name: "Task",
              arguments: JSON.stringify({
                description: "Sous-agent",
                prompt: "m8 cout:30000",
                subagent_type: "general-purpose",
              }),
            },
          },
        ],
      });
      send({}, "tool_calls");
      return finish();
    }
    // A side request (a title, a summary) is answered at once, in one piece.
    const side = (request.tools ?? []).length === 0 && !/\bm\d+\b/.test(prompt);
    const { pieces, every } = side ? { pieces: ["Banc"], every: 0 } : script(prompt);
    for (const [i, piece] of pieces.entries()) {
      if (res.destroyed) return;
      send(i === 0 ? { role: "assistant", content: piece } : { content: piece });
      if (every) await sleep(every);
    }
    send({}, "stop");
    finish();
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address() as { port: number };
  return { server, url: `http://127.0.0.1:${port}/v1`, origin: `http://127.0.0.1:${port}` };
}

/** A decision to put in the journal, `createdAt` in milliseconds. */
export interface SeededDecision {
  id: string;
  kind: "question" | "framing" | "merge" | "notice";
  question: object;
  recommendation?: string;
  createdAt?: number;
}

/** The throwaway machine: its folders, the model, the daemon. `close` stops everything and removes it. */
export interface World {
  /** Where the daemon's web server answers. */
  origin: string;
  /** A pairing code of `tmrw web pair`, spent by the bench's browser. */
  code: string;
  project: string;
  /** Runs `tmrw` in the project, as a person would in a terminal; its output, an error if it exits non-zero. */
  tmrw(...args: string[]): string;
  /** Like `tmrw`, but returns stdout and stderr and never throws on a failing exit. */
  tmrwErr(...args: string[]): { out: string; err: string };
  /** The Tailscale name the simulated machine is served under (`tailscale serve` is on). */
  served: string;
  /** Turns the simulated `tailscale serve` on or off. */
  serve(on: boolean): void;
  /** Runs `git` in the project; its output. */
  git(...args: string[]): string;
  /** The text of the backlog file of item `id` (`.tmrw/backlog/<id>-*.md`), empty when there is none. */
  backlogFile(id: string): string;
  /** Replaces the text of the backlog file of item `id`, as a hand edit would. */
  editBacklogFile(id: string, edit: (text: string) => string): void;
  asked: Asked[];
  /** Appends a pending row to the decisions of the journal, as the pilot would: the only place that knows the schema. */
  seedDecision(entry: SeededDecision): void;
  /** The state of each decision of the journal, by id, as its last row says. */
  decisionStates(): Record<string, string>;
  /** The text of each notice still pending in the journal. */
  pendingNotices(): string[];
  /** Runs `tmrw` with the machine's HOME in its project and returns what it prints. Asynchronous: the model answers from this process. */
  tmrwAsync(...args: string[]): Promise<string>;
  /** The end of the daemon's log, for a failure. */
  log(): string;
  /** The pilot's sessions that ended in error, from the whole daemon log. */
  autonomyFailures(): string[];
  close(): Promise<void>;
}

/** The binary to test: `--tmrw`, else `$TMRW_BIN`, else the debug build of the repository. */
export const defaultBinary = () =>
  process.env.TMRW_BIN ?? resolve(import.meta.dirname, "../../../target/debug/tmrw");

export async function startWorld(binary: string): Promise<World> {
  // Not under /tmp nor a cache folder: the daemon leaves those out of its projects.
  const dir = mkdtempSync("/var/tmp/tmrw-e2e-real.");
  const path = (sub: string) => join(dir, sub);
  for (const sub of ["home/config/tmrw", "home/data", "home/state", "home/cache", "tmp", "proj"])
    mkdirSync(path(sub), { recursive: true });
  mkdirSync(path("run"), { mode: 0o700 });
  writeFileSync(
    path("home/.gitconfig"),
    "[user]\n\tname = e2e\n\temail = e2e@example.test\n[init]\n\tdefaultBranch = main\n",
  );
  const env: NodeJS.ProcessEnv = {
    PATH: process.env.PATH,
    LANG: "fr_FR.UTF-8",
    HOME: path("home"),
    XDG_CONFIG_HOME: path("home/config"),
    XDG_DATA_HOME: path("home/data"),
    XDG_STATE_HOME: path("home/state"),
    XDG_CACHE_HOME: path("home/cache"),
    XDG_RUNTIME_DIR: path("run"),
    TMPDIR: path("tmp"),
    // The subscription account answers on the same local server: nothing reaches Anthropic.
    ANTHROPIC_BASE_URL: "",
  };
  const project = path("proj");
  const git = (...args: string[]) => execFileSync("git", args, { cwd: project, env, stdio: "ignore" });
  writeFileSync(join(project, "README.md"), "# démo\n");
  git("init", "-q");
  git("add", "-A");
  git("commit", "-qm", "démo");

  const asked: Asked[] = [];
  const model = await startModel(asked);
  env.ANTHROPIC_BASE_URL = model.origin;
  const port = await freePort();
  // A simulated Tailscale: the daemon and the CLI read its `status` and `serve status` at every request.
  const served = "box.tail1.ts.net";
  mkdirSync(path("bin"));
  writeFileSync(
    path("bin/tailscale"),
    [
      "#!/bin/sh",
      'case "$*" in',
      `  "status --json") echo '{"BackendState":"Running","Self":{"Online":true,"DNSName":"${served}."}}' ;;`,
      `  "serve status --json") if [ -e "${path("serve-off")}" ]; then echo '{}'; else echo '{"Web":{"${served}:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:${port}"}}}}}'; fi ;;`,
      "  *) exit 1 ;;",
      "esac",
      "",
    ].join("\n"),
    { mode: 0o755 },
  );
  env.PATH = `${path("bin")}:${process.env.PATH}`;
  writeFileSync(
    path("home/config/tmrw/tmrw.jsonc"),
    JSON.stringify(
      {
        lang: "fr",
        projects: { [project]: { level: "validate_all" } },
        model: MODELS[0],
        executorModel: MODELS[0],
        strongModel: MODELS[0],
        endpoints: {
          mock: { base_url: model.url, models: MODELS.map((m) => m.split("/")[1]) },
        },
        web: { port },
      },
      null,
      2,
    ),
  );
  const tmrw = (...args: string[]) =>
    execFileSync(binary, args, { cwd: project, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  const tmrwErr = (...args: string[]) => {
    const r = spawnSync(binary, args, { cwd: project, env, encoding: "utf8" });
    return { out: r.stdout, err: r.stderr };
  };
  const gitOut = (...args: string[]) =>
    execFileSync("git", args, { cwd: project, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  const backlogName = (id: string) =>
    readdirSync(join(project, ".tmrw/backlog")).find((f) => f.startsWith(`${id}-`) && f.endsWith(".md"));
  const backlogFile = (id: string) => {
    try {
      const name = backlogName(id);
      return name ? readFileSync(join(project, ".tmrw/backlog", name), "utf8") : "";
    } catch {
      return "";
    }
  };
  const editBacklogFile = (id: string, edit: (text: string) => string) => {
    const name = backlogName(id);
    if (!name) throw new Error(`pas de fichier de backlog pour ${id}`);
    const file = join(project, ".tmrw/backlog", name);
    writeFileSync(file, edit(readFileSync(file, "utf8")));
  };
  const journal = () => new DatabaseSync(path("home/data/tmrw/journal.db"), { timeout: 5000 });
  const seedDecision = (e: SeededDecision) => {
    const db = journal();
    try {
      const at = e.createdAt ?? Date.now();
      db.prepare(
        "INSERT INTO decisions (id, session_id, project, kind, question, recommendation, reversible, due_at, state, answer, settled_by, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, 1, NULL, 'pending', NULL, NULL, ?, ?)",
      ).run(
        e.id,
        `s-${e.id}`,
        project,
        e.kind,
        JSON.stringify(e.question),
        e.recommendation === undefined ? null : JSON.stringify(e.recommendation),
        at,
        at,
      );
    } finally {
      db.close();
    }
  };
  const decisionStates = () => {
    const db = journal();
    try {
      const rows = db.prepare("SELECT id, state FROM decisions ORDER BY seq").all() as {
        id: string;
        state: string;
      }[];
      return Object.fromEntries(rows.map((r) => [r.id, r.state]));
    } finally {
      db.close();
    }
  };
  const pendingNotices = () => {
    const db = journal();
    try {
      const rows = db
        .prepare(
          "SELECT d.question FROM decisions d WHERE d.kind = 'notice' AND d.state = 'pending' AND NOT EXISTS (SELECT 1 FROM decisions l WHERE l.id = d.id AND l.seq > d.seq)",
        )
        .all() as { question: string }[];
      return rows.map((r) => String(JSON.parse(r.question).notice ?? ""));
    } finally {
      db.close();
    }
  };
  const runAsync = (...args: string[]) =>
    new Promise<string>((done, fail) =>
      execFile(
        binary,
        args,
        { cwd: project, env, encoding: "utf8", timeout: 180_000 },
        (error, stdout, stderr) =>
          error ? fail(new Error(`tmrw ${args.join(" ")} : ${error.message}\n${stderr}`)) : done(stdout),
      ),
    );
  // A Max subscription, imported as Claude Code keeps it: the throwaway HOME's, never the person's.
  mkdirSync(path("home/.claude"), { recursive: true });
  writeFileSync(
    path("home/.claude/.credentials.json"),
    JSON.stringify({
      claudeAiOauth: {
        accessToken: "sk-ant-oat-e2e-access",
        refreshToken: "sk-ant-ort-e2e-refresh",
        expiresAt: 4_102_444_800_000,
        subscriptionType: "max",
        rateLimitTier: "default_claude_max_5x",
      },
      mcpOAuth: {},
    }),
  );
  tmrw("--no-daemon", "auth", "import", "--source", "claude-code");
  const out = openSync(path("daemon.out"), "a");
  // Own process group, killed whole if `daemon stop` fails; its sessions stop with `daemon stop`.
  const daemon: ChildProcess = spawn(binary, ["daemon", "run"], {
    cwd: project,
    env,
    stdio: ["ignore", out, out],
    detached: true,
  });
  // A bench that ends with `process.exit` (its console guard) never reaches `close`: the daemon and the machine go anyway.
  const leave = () => {
    try {
      tmrw("daemon", "stop");
    } catch {}
    try {
      if (daemon.pid) process.kill(-daemon.pid, "SIGKILL");
    } catch {}
    if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true });
  };
  process.once("exit", leave);
  const log = () => {
    const read = (file: string) => {
      try {
        return readFileSync(file, "utf8");
      } catch {
        return "";
      }
    };
    return `${read(path("daemon.out"))}\n${read(path("home/state/tmrw/daemon.log"))}`
      .split("\n")
      .slice(-80)
      .join("\n");
  };
  const close = async () => {
    try {
      tmrw("daemon", "stop");
    } catch {}
    await new Promise((done) => {
      if (daemon.exitCode !== null || daemon.signalCode !== null) return done(null);
      daemon.once("exit", done);
      setTimeout(() => {
        try {
          if (daemon.pid) process.kill(-daemon.pid, "SIGKILL");
        } catch {}
        done(null);
      }, 10_000);
    });
    process.off("exit", leave);
    model.server.closeAllConnections();
    model.server.close();
    if (process.env.KEEP) console.error(`gardé : ${dir}`);
    else rmSync(dir, { recursive: true, force: true });
  };
  try {
    const origin = `http://127.0.0.1:${port}`;
    for (let i = 0; ; i++) {
      if (daemon.exitCode !== null) throw new Error(`le daemon s'est arrêté\n${log()}`);
      try {
        if ((await fetch(`${origin}/`)).status < 500) break;
      } catch {}
      if (i > 300) throw new Error(`le daemon ne répond pas sur ${origin}\n${log()}`);
      await sleep(100);
    }
    tmrw("project", "add");
    // The bench tests the web; the pilot has its own daemon tests.
    tmrw("autopilot", "off");
    const code = /Code: (\S+)/.exec(tmrw("web", "pair"))?.[1];
    if (!code) throw new Error("`tmrw web pair` ne donne pas de code");
    return {
      origin,
      code,
      project,
      tmrw,
      tmrwErr,
      served,
      serve: (on: boolean) =>
        on ? rmSync(path("serve-off"), { force: true }) : writeFileSync(path("serve-off"), ""),
      git: gitOut,
      backlogFile,
      editBacklogFile,
      tmrwAsync: runAsync,
      asked,
      seedDecision,
      decisionStates,
      pendingNotices,
      log,
      autonomyFailures: () => {
        try {
          return readFileSync(path("home/state/tmrw/daemon.log"), "utf8")
            .split("\n")
            .filter(
              (l) => l.includes("[autonomy]") && (l.includes("ended in error") || l.includes("failed after")),
            );
        } catch {
          return [];
        }
      },
      close,
    };
  } catch (e) {
    await close();
    throw e;
  }
}

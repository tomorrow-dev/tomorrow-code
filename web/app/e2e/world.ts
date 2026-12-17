// La machine jetable des bancs contre le vrai daemon : un HOME et des XDG à elle, un projet git, le daemon `tmrw`
// construit avec le front (`--features web`) et un modèle scripté derrière un endpoint Chat Completions local (rien ne
// sort de la machine), comme `crates/tmrw/tests/pilot_world`. Les réponses du modèle arrivent en morceaux espacés :
// le flux se voit dans la page.
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer, type IncomingMessage, type Server } from "node:http";
import { join, resolve } from "node:path";
import { freePort, sleep } from "./cdp.ts";

/** The models of the endpoint: the session starts on the first, the page switches to the second. */
export const MODELS = ["mock/alpha", "mock/beta"] as const;

/** A request the model received: the model asked and the last thing the person said. */
export interface Asked {
  model: string;
  prompt: string;
}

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

/** The model: streams its answer piece by piece, logs every request. */
async function startModel(asked: Asked[]): Promise<{ server: Server; url: string }> {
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
    const messages: { role: string; content: unknown }[] = request.messages ?? [];
    const user = messages.filter((m) => m.role === "user").at(-1);
    const prompt = textOf(user?.content);
    asked.push({ model: String(request.model ?? ""), prompt });
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    const send = (delta: object, finish: string | null = null) =>
      res.write(
        `data: ${JSON.stringify({
          id: "mock",
          object: "chat.completion.chunk",
          model: request.model,
          choices: [{ index: 0, delta, finish_reason: finish }],
        })}\n\n`,
      );
    // A side request (a title, a summary) is answered at once, in one piece.
    const side = (request.tools ?? []).length === 0 && !/\bm\d+\b/.test(prompt);
    const { pieces, every } = side ? { pieces: ["Banc"], every: 0 } : script(prompt);
    for (const [i, piece] of pieces.entries()) {
      if (res.destroyed) return;
      send(i === 0 ? { role: "assistant", content: piece } : { content: piece });
      if (every) await sleep(every);
    }
    send({}, "stop");
    res.write(
      `data: ${JSON.stringify({
        id: "mock",
        object: "chat.completion.chunk",
        model: request.model,
        choices: [],
        usage: { prompt_tokens: 100, completion_tokens: 20, total_tokens: 120 },
      })}\n\n`,
    );
    res.end("data: [DONE]\n\n");
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address() as { port: number };
  return { server, url: `http://127.0.0.1:${port}/v1` };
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
  /** Runs `git` in the project; its output. */
  git(...args: string[]): string;
  /** The text of the backlog file of item `id` (`.tmrw/backlog/<id>-*.md`), empty when there is none. */
  backlogFile(id: string): string;
  /** Replaces the text of the backlog file of item `id`, as a hand edit would. */
  editBacklogFile(id: string, edit: (text: string) => string): void;
  asked: Asked[];
  /** The end of the daemon's log, for a failure. */
  log(): string;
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
  };
  const project = path("proj");
  const git = (...args: string[]) => execFileSync("git", args, { cwd: project, env, stdio: "ignore" });
  writeFileSync(join(project, "README.md"), "# démo\n");
  git("init", "-q");
  git("add", "-A");
  git("commit", "-qm", "démo");

  const asked: Asked[] = [];
  const model = await startModel(asked);
  const port = await freePort();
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
          mock: { base_url: model.url, local: true, models: MODELS.map((m) => m.split("/")[1]) },
        },
        web: { port },
      },
      null,
      2,
    ),
  );
  const tmrw = (...args: string[]) =>
    execFileSync(binary, args, { cwd: project, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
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
    const code = /Code: (\S+)/.exec(tmrw("web", "pair"))?.[1];
    if (!code) throw new Error("`tmrw web pair` ne donne pas de code");
    return { origin, code, project, tmrw, git: gitOut, backlogFile, editBacklogFile, asked, log, close };
  } catch (e) {
    await close();
    throw e;
  }
}

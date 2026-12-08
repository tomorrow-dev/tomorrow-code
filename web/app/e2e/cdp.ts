// Banc commun des tests navigateur : faux daemon, Vite et Chrome sans tête pilotés par CDP.
import { type ChildProcess, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** Every page of the client, with the fake daemon's ids. */
export const PAGES = [
  "/",
  "/sessions",
  "/objectifs",
  "/objectif?o=t2",
  "/tickets",
  "/kanban",
  "/roadmap",
  "/capacite",
  "/journal",
  "/pull-requests",
  "/livraison?pr=93",
  "/extensions",
  "/reglages",
  "/systeme",
  "/nouvelle",
  "/session?s=sse",
  "/session?s=bench",
];

export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

interface Reply {
  result?: {
    targetId?: string;
    sessionId?: string;
    data?: string;
    result?: { value?: unknown };
    exceptionDetails?: unknown;
  };
}

export interface Page {
  send(method: string, params?: object): Promise<Reply>;
  /** Evaluates `expression` in the page and returns its value (promises awaited). */
  eval<T>(expression: string): Promise<T>;
  /** Sets the viewport and the color scheme the page sees. */
  view(width: number, dark?: boolean): Promise<void>;
  open(path: string): Promise<void>;
}

async function waitFor(url: string): Promise<void> {
  for (let i = 0; i < 150; i++) {
    try {
      await fetch(url);
      return;
    } catch {
      await sleep(200);
    }
  }
  throw new Error(`${url} ne répond pas`);
}

/**
 * Starts the fake daemon (`scenario`, no tick: nothing moves unless the test asks), Vite and Chrome, runs `body` on
 * one page and stops everything, whatever happens. The fake daemon listens on 8787: one bench at a time.
 */
export async function bench(
  opts: { chrome: string; scenario: string; port: number; server?: string[] },
  body: (page: Page) => Promise<void>,
): Promise<void> {
  const children: ChildProcess[] = [];
  const run = (cmd: string, args: string[]) => children.push(spawn(cmd, args, { stdio: "ignore" }));
  const vite = opts.port;
  const debug = opts.port + 1000;
  run("node", ["dev/server.ts", "--scenario", opts.scenario, "--tick", "0", ...(opts.server ?? [])]);
  run("pnpm", ["exec", "vite", "--host", "127.0.0.1", "--port", String(vite), "--strictPort"]);
  const profile = mkdtempSync(join(tmpdir(), "tmrw-e2e-"));
  run(opts.chrome, [
    "--headless=new",
    "--no-first-run",
    "--disable-gpu",
    "--hide-scrollbars",
    "--font-render-hinting=none",
    `--remote-debugging-port=${debug}`,
    `--user-data-dir=${profile}`,
    "about:blank",
  ]);
  try {
    await Promise.all([
      waitFor("http://127.0.0.1:8787/api/snapshot"),
      waitFor(`http://127.0.0.1:${vite}/`),
      waitFor(`http://127.0.0.1:${debug}/json/version`),
    ]);
    const version = (await (await fetch(`http://127.0.0.1:${debug}/json/version`)).json()) as {
      webSocketDebuggerUrl: string;
    };
    const ws = new WebSocket(version.webSocketDebuggerUrl);
    await new Promise((r) => {
      ws.onopen = r;
    });
    let id = 0;
    const pending = new Map<number, (m: Reply) => void>();
    ws.onmessage = (e) => {
      const m = JSON.parse(String(e.data));
      pending.get(m.id)?.(m);
    };
    const raw = (method: string, params: object = {}, sessionId?: string) =>
      new Promise<Reply>((resolve) => {
        const i = ++id;
        pending.set(i, resolve);
        ws.send(JSON.stringify({ id: i, method, params, sessionId }));
      });
    const target = await raw("Target.createTarget", { url: "about:blank" });
    const sid = (await raw("Target.attachToTarget", { targetId: target.result?.targetId, flatten: true }))
      .result?.sessionId;
    const send = (method: string, params: object = {}) => raw(method, params, sid);
    await send("Page.enable");
    await send("Runtime.enable");
    const page: Page = {
      send,
      async eval<T>(expression: string) {
        const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
        if (r.result?.exceptionDetails) throw new Error(`${expression.slice(0, 80)}… a levé une exception`);
        return r.result?.result?.value as T;
      },
      async view(width, dark = true) {
        await send("Emulation.setDeviceMetricsOverride", {
          width,
          height: 900,
          deviceScaleFactor: 1,
          mobile: width < 640,
        });
        await send("Emulation.setEmulatedMedia", {
          features: [{ name: "prefers-color-scheme", value: dark ? "dark" : "light" }],
        });
      },
      async open(path) {
        await send("Page.navigate", { url: `http://127.0.0.1:${vite}${path}` });
      },
    };
    await body(page);
  } finally {
    // Chrome writes its profile until it exits: removed after, or `rmdir` meets a fresh file.
    await Promise.all(
      children.map(
        (c) =>
          new Promise((done) => {
            if (c.exitCode !== null || c.signalCode !== null) return done(null);
            c.once("exit", done);
            c.kill();
            setTimeout(done, 5000);
          }),
      ),
    );
    // Its helper processes may still write a moment: tried a few times, never failing the test.
    for (let i = 0; i < 10; i++) {
      try {
        rmSync(profile, { recursive: true, force: true });
        break;
      } catch {
        await sleep(500);
      }
    }
  }
}

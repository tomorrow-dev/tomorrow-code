// Banc commun des tests navigateur : faux daemon, Vite et Chrome sans tête pilotés par CDP.
import { type ChildProcess, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
} from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** Every page of the client, with the fake daemon's ids. */
export const PAGES = [
  "/",
  "/sessions",
  "/autonomy",
  "/work",
  "/work?v=board",
  "/work?v=timeline",
  "/work?v=milestones",
  "/work?v=triage",
  "/capacity",
  "/journal",
  "/pull-requests",
  "/delivery?pr=93",
  "/extensions",
  "/settings",
  "/settings/permissions",
  "/settings/projects",
  "/settings/system",
  "/new",
  "/session?s=sse",
  "/session?s=bench",
];

/** Runs in the page: resolves once the DOM has not changed for `quiet` ms and the page is not the empty fallback. */
const quietFor = (quiet: number) => `new Promise((done) => {
  let last = performance.now();
  const seen = new MutationObserver(() => { last = performance.now(); });
  seen.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
  const start = performance.now();
  const check = setInterval(() => {
    if ((performance.now() - last > ${quiet} && !document.querySelector("main.page:empty")) || performance.now() - start > 20000) {
      clearInterval(check);
      seen.disconnect();
      done(true);
    }
  }, 50);
})`;

export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const BUILDS = ".e2e-build";
/** What the client is built from: a change in any of these makes a new build. */
const SOURCES = ["src", "public", "sw", "index.html", "vite.config.ts", "package.json", "pnpm-lock.yaml"];

function filesUnder(path: string): string[] {
  if (!statSync(path).isDirectory()) return [path];
  return readdirSync(path)
    .sort()
    .flatMap((name) => filesUnder(join(path, name)));
}

/**
 * The built client, shared between benches: `.e2e-build/<hash of the sources>`, built once and reused while `src` and
 * the rest of the sources are unchanged. Built aside and renamed in one step, so a bench that starts at the same moment
 * never serves a half-written folder.
 */
export async function builtClient(): Promise<string> {
  const hash = createHash("sha256");
  for (const file of SOURCES.flatMap(filesUnder)) hash.update(file).update(readFileSync(file));
  const dir = join(BUILDS, hash.digest("hex").slice(0, 12));
  if (existsSync(join(dir, "index.html"))) return dir;
  mkdirSync(BUILDS, { recursive: true });
  const aside = `${dir}.${process.pid}`;
  const code = await new Promise<number | null>((done) =>
    spawn("pnpm", ["exec", "vite", "build", "--outDir", aside, "--emptyOutDir", "--logLevel", "error"], {
      stdio: "inherit",
    }).once("exit", done),
  );
  if (code !== 0) throw new Error("le build du client a échoué");
  try {
    renameSync(aside, dir);
  } catch {
    // Another bench finished the same build first.
    rmSync(aside, { recursive: true, force: true });
  }
  // Builds of older sources: kept a day, a bench started earlier may still serve one.
  for (const name of readdirSync(BUILDS)) {
    const old = join(BUILDS, name);
    if (old !== dir && Date.now() - statSync(old).mtimeMs > 86_400_000)
      rmSync(old, { recursive: true, force: true });
  }
  return dir;
}

/** A port the system holds free for the moment: asked with port 0, so two benches never choose the same one. */
export const freePort = () =>
  new Promise<number>((resolve, reject) => {
    const probe = createServer();
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address() as { port: number };
      probe.close(() => resolve(port));
    });
  });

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
  /**
   * Waits for the page to be calm instead of a fixed delay: no request in flight (the open streams aside) for a
   * moment, then the DOM left alone for `quiet` ms and `main` not empty. Gives up after 20 s, the checks that follow say what is missing.
   */
  settle(quiet?: number): Promise<void>;
  /** Where the client answers (Vite) and where the fake daemon does: both ports are this bench's own. */
  origin: string;
  daemon: string;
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
 * Starts the fake daemon (`scenario`, no tick: nothing moves unless the test asks), `vite preview` on the shared build and Chrome, runs `body` on
 * one page and stops everything, whatever happens. The fake daemon, Vite and Chrome's debugging port take free ports
 * chosen at the start (the client reaches the daemon through Vite's proxy, set by `TMRW_DEV_PORT`): benches run in parallel.
 *
 * Console guard: any console error/warning/assert, uncaught exception, log error/warning, HTTP status >= 400 or lost
 * request (cancellations aside) ends the bench with exit code 1 and the list of occurrences with their page. A bench
 * may declare an expected one in `allow` (matched against the message; justify each pattern in a comment).
 *
 * With `real`, the bench drives a real daemon that serves its own front (a build with the `web` feature) instead of the
 * fake daemon and Vite: `real.origin` is where it answers, `real.pair` the pairing path (`/pair#<code>`) that gives
 * the browser its cookie, opened first.
 */
export async function bench(
  opts: {
    chrome: string;
    scenario: string;
    server?: string[];
    allow?: RegExp[];
    /** `reach`: the origin Node probes instead of `origin`, when Chrome goes by a name Node cannot resolve. */
    real?: { origin: string; pair: string; reach?: string };
    /** Added to Chrome's command line (a phone's user agent, a host mapping). */
    chromeArgs?: string[];
  },
  body: (page: Page) => Promise<void>,
): Promise<void> {
  const children: ChildProcess[] = [];
  const occurrences: string[] = [];
  let current = "about:blank";
  const urls = new Map<string, string>();
  /** Requests in flight, without the streams of events that stay open as long as the page does. */
  const inflight = new Set<string>();
  const report = (what: string) => {
    if (opts.allow?.some((re) => re.test(what))) return;
    const line = `${current} ${what}`;
    if (!occurrences.includes(line)) occurrences.push(line);
  };
  const where = (stack?: { callFrames: { functionName: string; url: string; lineNumber: number }[] }) =>
    (stack?.callFrames ?? [])
      .slice(0, 4)
      .map((f) => `${f.functionName || "?"}@${f.url.replace(/^https?:\/\/[^/]+/, "")}:${f.lineNumber + 1}`)
      .join(" < ");
  const guard = (method: string, p: Record<string, any>) => {
    if (method === "Page.loadEventFired") loaded?.();
    else if (method === "Page.frameNavigated" && !p.frame.parentId) {
      current = p.frame.url.replace(/^https?:\/\/[^/]+/, "");
      // The requests of the page left never say they ended (the POST of `/pair` that replaces the page): the
      // next `settle` would wait for them for its whole 20 s.
      inflight.clear();
    } else if (method === "Runtime.consoleAPICalled" && /^(error|warning|assert)$/.test(p.type))
      report(
        `console.${p.type}: ${(p.args ?? []).map((a: any) => a.value ?? a.description ?? a.type).join(" ")} [${where(p.stackTrace)}]`,
      );
    else if (method === "Runtime.exceptionThrown")
      report(
        `exception: ${p.exceptionDetails.exception?.description ?? p.exceptionDetails.text} [${where(p.exceptionDetails.stackTrace)}]`,
      );
    // Failed loads also reach the log as « network » entries: the Network events below say it better.
    else if (
      method === "Log.entryAdded" &&
      /^(error|warning)$/.test(p.entry.level) &&
      p.entry.source !== "network"
    )
      report(`log.${p.entry.level}: ${p.entry.text} ${p.entry.url ?? ""}`.trim());
    else if (method === "Network.requestWillBeSent") {
      urls.set(p.requestId, p.request.url);
      // The favicon is fetched by the browser itself: DevTools never says it finished.
      if (!/\/events(\?|$)|\/icons\//.test(p.request.url)) inflight.add(p.requestId);
    } else if (method === "Network.loadingFinished") inflight.delete(p.requestId);
    else if (method === "Network.responseReceived" && p.response.status >= 400)
      report(`HTTP ${p.response.status} ${p.response.url}`);
    else if (method === "Network.loadingFailed") {
      inflight.delete(p.requestId);
      if (!p.canceled) report(`requête perdue: ${p.errorText} ${urls.get(p.requestId) ?? ""}`.trim());
    }
  };
  let loaded: (() => void) | undefined;
  let failure: unknown;
  // Own process group: `pnpm exec vite` and Chrome leave children that outlive a plain kill, and keep their port.
  const run = (cmd: string, args: string[], env: Record<string, string> = {}) =>
    children.push(spawn(cmd, args, { stdio: "ignore", detached: true, env: { ...process.env, ...env } }));
  const built = opts.real ? "" : await builtClient();
  const [daemon, vite, debug] = [await freePort(), await freePort(), await freePort()];
  if (!opts.real)
    run("node", [
      "dev/server.ts",
      "--port",
      String(daemon),
      "--scenario",
      opts.scenario,
      "--tick",
      "0",
      ...(opts.server ?? []),
    ]);
  if (!opts.real)
    run(
      "pnpm",
      [
        "exec",
        "vite",
        "preview",
        "--outDir",
        built,
        "--host",
        "127.0.0.1",
        "--port",
        String(vite),
        "--strictPort",
      ],
      { TMRW_DEV_PORT: String(daemon) },
    );
  const profile = mkdtempSync(join(tmpdir(), "tmrw-e2e-"));
  run(opts.chrome, [
    "--headless=new",
    "--no-first-run",
    "--disable-gpu",
    "--hide-scrollbars",
    // A page left by `Page.navigate` would stay alive in the back/forward cache with its open event stream, and the
    // seventh page of a run would wait for one of the six connections Chrome allows per host.
    "--disable-features=BackForwardCache",
    "--font-render-hinting=none",
    `--remote-debugging-port=${debug}`,
    `--user-data-dir=${profile}`,
    ...(opts.chromeArgs ?? []),
    "about:blank",
  ]);
  try {
    await Promise.all([
      opts.real
        ? waitFor(opts.real.reach ?? opts.real.origin)
        : waitFor(`http://127.0.0.1:${daemon}/api/snapshot`),
      opts.real ? Promise.resolve() : waitFor(`http://127.0.0.1:${vite}/`),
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
      if (m.method) guard(m.method, m.params);
      else pending.get(m.id)?.(m);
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
    // The guided tour of the first launch has its own scenario: the other benches start with it done.
    await send("Page.addScriptToEvaluateOnNewDocument", {
      source: "if (!location.search.includes('tour')) localStorage.setItem('tmrw.tour', 'done')",
    });
    await send("Runtime.enable");
    await send("Log.enable");
    await send("Network.enable");
    // The built client registers its service worker: it would answer from its cache and hide what the daemon says.
    // Against a real daemon the worker stays: it is part of what the audit watches (the offline banner).
    if (!opts.real) await send("Network.setBypassServiceWorker", { bypass: true });
    const page: Page = {
      origin: opts.real?.origin ?? `http://127.0.0.1:${vite}`,
      daemon: opts.real?.origin ?? `http://127.0.0.1:${daemon}`,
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
      async settle(quiet = 500) {
        const start = Date.now();
        let busy = Date.now();
        while (Date.now() - busy < 300 && Date.now() - start < 20000) {
          if (inflight.size > 0) busy = Date.now();
          await sleep(50);
        }
        if (inflight.size > 0) console.error(`attente: ${[...inflight].map((id) => urls.get(id)).join(" ")}`);
        await page.eval(quietFor(quiet));
      },
      async open(path) {
        // Resolves on the `load` event, so what follows never runs in the page being left.
        const done = new Promise<void>((resolve) => {
          loaded = resolve;
          setTimeout(resolve, 15000);
        });
        await send("Page.navigate", { url: `${page.origin}${path}` });
        await done;
      },
    };
    if (opts.real) {
      await page.open(opts.real.pair);
      await page.settle();
    }
    await body(page);
  } catch (e) {
    failure = e;
  } finally {
    // Chrome writes its profile until it exits: removed after, or `rmdir` meets a fresh file.
    await Promise.all(
      children.map(
        (c) =>
          new Promise((done) => {
            if (c.exitCode !== null || c.signalCode !== null) return done(null);
            c.once("exit", done);
            if (c.pid) process.kill(-c.pid);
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
  for (const line of occurrences) console.error(`console: ${line}`);
  if (failure) throw failure;
  if (occurrences.length) {
    console.error(`${occurrences.length} occurrence(s) dans la console du navigateur`);
    process.exit(1);
  }
}

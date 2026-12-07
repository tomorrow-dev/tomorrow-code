// Débordements : faux daemon aux textes extrêmes + Vite + Chrome sans tête (CDP), chaque page à 375, 1024 et 1440 px.
// Échoue si la page défile en largeur, si un élément dépasse de sa boîte ou y est coupé sans défilement voulu.
// Usage : node e2e/overflow.ts [--chrome /usr/bin/google-chrome]
import { type ChildProcess, spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });
const WIDTHS = [375, 1024, 1440];
const PAGES = [
  "/",
  "/sessions",
  "/objectifs",
  "/objectif?o=t2",
  "/tickets",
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
const children: ChildProcess[] = [];
const run = (cmd: string, args: string[]) => {
  const p = spawn(cmd, args, { stdio: "ignore" });
  children.push(p);
  return p;
};
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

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
 * Runs in the page: what overflows, as `selector: scrollWidth > clientWidth` (sideways) or `selector: ↕ scrollHeight >
 * clientHeight` (cut at the bottom). A box that scrolls, a text that ends in `…`, a title clamped on purpose
 * (`line-clamp`) and an output cut at twelve lines with « Afficher tout » are wanted; a `pre` must scroll or wrap.
 */
const PROBE = `(() => {
  const out = [];
  const root = document.scrollingElement;
  if (root.scrollWidth > innerWidth + 1) out.push("page: " + root.scrollWidth + " > " + innerWidth);
  const name = (el) => el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") +
    [...el.classList].slice(0, 3).map((c) => "." + c).join("");
  const path = (el) => [el.parentElement, el].filter(Boolean).map(name).join(" > ");
  for (const el of document.body.querySelectorAll("*")) {
    if (!(el instanceof HTMLElement) || el.closest(".xterm, .cm-editor, svg, [hidden]")) continue;
    if (el.parentElement?.closest("pre")) continue;
    const cs = getComputedStyle(el);
    if (cs.display === "inline" || cs.display === "none" || cs.display === "contents") continue;
    if (el.clientWidth > 0 && el.scrollWidth > el.clientWidth + 1 && !/auto|scroll/.test(cs.overflowX)
        && cs.textOverflow !== "ellipsis")
      out.push(path(el) + ": " + el.scrollWidth + " > " + el.clientWidth);
    // An output cut at twelve lines has its « Afficher tout » under it: cut on purpose too.
    const clamped = (cs.webkitLineClamp !== "none" && cs.webkitLineClamp !== "") || el.matches(".clamp.cut > pre");
    if (el.clientHeight > 0 && el.scrollHeight > el.clientHeight + 2 && /hidden|clip/.test(cs.overflowY)
        && !clamped && el.textContent.trim())
      out.push(path(el) + ": ↕ " + el.scrollHeight + " > " + el.clientHeight);
  }
  return out;
})()`;

run("node", ["dev/server.ts", "--scenario", "extreme", "--tick", "0"]);
run("pnpm", ["exec", "vite", "--host", "127.0.0.1", "--port", "5198", "--strictPort"]);
run(values.chrome as string, [
  "--headless=new",
  "--no-first-run",
  "--disable-gpu",
  "--remote-debugging-port=9445",
  `--user-data-dir=${mkdtempSync(join(tmpdir(), "tmrw-overflow-"))}`,
  "about:blank",
]);

const found: string[] = [];
let failure: unknown;
try {
  await Promise.all([
    waitFor("http://127.0.0.1:8787/api/snapshot"),
    waitFor("http://127.0.0.1:5198/"),
    waitFor("http://127.0.0.1:9445/json/version"),
  ]);
  const version = (await (await fetch("http://127.0.0.1:9445/json/version")).json()) as {
    webSocketDebuggerUrl: string;
  };
  const ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((r) => {
    ws.onopen = r;
  });
  let id = 0;
  const pending = new Map<number, (m: { result?: unknown }) => void>();
  ws.onmessage = (e) => {
    const m = JSON.parse(String(e.data));
    pending.get(m.id)?.(m);
  };
  const send = (method: string, params: object = {}, sessionId?: string) =>
    new Promise<{ result?: { targetId?: string; sessionId?: string; result?: { value?: unknown } } }>(
      (resolve) => {
        const i = ++id;
        pending.set(i, resolve as (m: { result?: unknown }) => void);
        ws.send(JSON.stringify({ id: i, method, params, sessionId }));
      },
    );
  const target = await send("Target.createTarget", { url: "about:blank" });
  const attached = await send("Target.attachToTarget", { targetId: target.result?.targetId, flatten: true });
  const sid = attached.result?.sessionId;
  await send("Page.enable", {}, sid);
  for (const width of WIDTHS) {
    await send(
      "Emulation.setDeviceMetricsOverride",
      { width, height: 900, deviceScaleFactor: 1, mobile: width < 640 },
      sid,
    );
    for (const page of PAGES) {
      await send("Page.navigate", { url: `http://127.0.0.1:5198${page}` }, sid);
      await sleep(2000);
      // Brings in the lazy sections below the fold.
      await send("Runtime.evaluate", { expression: "window.scrollTo(0, document.body.scrollHeight)" }, sid);
      await sleep(700);
      const out = (await send("Runtime.evaluate", { expression: PROBE, returnByValue: true }, sid)).result
        ?.result?.value as string[] | undefined;
      if (!Array.isArray(out)) throw new Error(`la sonde n'a pas tourné sur ${page} à ${width} px`);
      for (const line of out) found.push(`${width}px ${page} ${line}`);
    }
  }
} catch (e) {
  failure = e;
} finally {
  for (const c of children) c.kill();
}
if (failure) {
  console.error(failure);
  process.exit(1);
}
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} débordement(s)` : "ok");
process.exit(found.length ? 1 : 0);

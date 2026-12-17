// Captures de référence : chaque page à 375, 1024 et 1440 px, en clair et en sombre, écrites en PNG dans le dossier
// donné (par défaut `shots/`, ignoré par git). Sert à relire une refonte à l'œil et à comparer deux états.
// Avec `--public`, seules les captures de la vitrine (docs/public/screens) : mode sombre, 1440 et 390 px, une langue.
// Avec `--check`, une garde : les pages principales (1440 px, et 1920 et 1280 px pour les plus denses, en clair et en sombre), horloge figée et sans animation, comparées pixel à pixel à la base
// committée (`e2e/shots-baseline/`) ; code 1 et images de diff dans web/app/shots-diff au moindre écart. `--update`
// refait la base.
// Usage : node e2e/shots.ts [--out dossier] [--public] [--check | --update] [--chrome /usr/bin/google-chrome]
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench, PAGES, type Page, sleep } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    chrome: { type: "string", default: "google-chrome" },
    out: { type: "string", default: "shots" },
    public: { type: "boolean", default: false },
    check: { type: "boolean", default: false },
    update: { type: "boolean", default: false },
  },
});
const out = (values.public && values.out === "shots" ? "../../docs/public/screens" : values.out) as string;
/** The showcase: name and page, the same list at each width. */
const PUBLIC: [string, string, string?][] = [
  ["accueil", "/"],
  ["session", "/session?s=sse"],
  ["tableau", "/work?v=board"],
  ["liste", "/work?v=list"],
  ["frise", "/work?v=timeline"],
  ["triage", "/work?v=list", ".wk-skills"],
  ["autonomie", "/autonomy"],
  ["usage", "/capacity"],
];

/** The guarded pages: name, path, what to do once it is calm, and whether it is also taken at 1920 and 1280 px. */
const GUARDED: [string, string, string?, boolean?][] = [
  ["accueil", "/", undefined, true],
  ["travail-tableau", "/work?v=board&item=k7m2", undefined, true],
  ["travail-liste", "/work?v=list"],
  ["sessions", "/sessions?s=sse"],
  ["session", "/session?s=sse", undefined, true],
  ["reglages", "/settings"],
  ["extensions", "/extensions"],
  ["capacite", "/capacity"],
  ["journal", "/journal"],
  ["journal-semaine", "/journal?view=bilan&period=week"],
  [
    "palette",
    "/",
    `document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }))`,
  ],
  // Opened, closed and opened again: the first opening loads the history, the focus lands before it on the first time.
  [
    "cloche",
    "/",
    `(async () => {
      const bell = document.querySelector(".bell");
      bell.click();
      await new Promise((r) => setTimeout(r, 800));
      bell.click();
      await new Promise((r) => setTimeout(r, 100));
      bell.click();
    })()`,
  ],
];
const BASELINE = "e2e/shots-baseline";
const DIFFS = join(import.meta.dirname, "..", "shots-diff");
/** 2026-12-10 09:30 UTC, a Thursday morning: the clock of the daemon and of the page stops there. */
const CLOCK = 1_796_895_000;
/** A pixel differs when one channel moves by more than this; a capture differs past `PIXELS` such pixels. */
const CHANNEL = 32;
const PIXELS = 40;
/** The fake daemon plays the live session `sse` for 11 s from each opening: captured once it has played. */
const LIVE_MS = 12_000;

/** Runs in the page: compares two PNGs (data URLs), returns the count of differing pixels and an image of them. */
const compare = `async (a, b, channel) => {
  const load = (src) => new Promise((ok, ko) => { const i = new Image(); i.onload = () => ok(i); i.onerror = ko; i.src = src; });
  const [x, y] = await Promise.all([load(a), load(b)]);
  if (x.width !== y.width || x.height !== y.height) return { count: -1 };
  const pixels = (img) => {
    const c = document.createElement("canvas");
    c.width = img.width; c.height = img.height;
    const g = c.getContext("2d"); g.drawImage(img, 0, 0);
    return [c, g, g.getImageData(0, 0, img.width, img.height)];
  };
  const [, , pa] = pixels(x);
  const [c, g, pb] = pixels(y);
  const out = g.createImageData(c.width, c.height);
  let count = 0;
  for (let i = 0; i < pa.data.length; i += 4) {
    const far = Math.max(Math.abs(pa.data[i] - pb.data[i]), Math.abs(pa.data[i + 1] - pb.data[i + 1]), Math.abs(pa.data[i + 2] - pb.data[i + 2]));
    const grey = (pb.data[i] + pb.data[i + 1] + pb.data[i + 2]) / 3;
    if (far > channel) { count++; out.data.set([255, 0, 64, 255], i); }
    else out.data.set([grey, grey, grey, 64], i);
  }
  g.putImageData(out, 0, 0);
  return { count, diff: c.toDataURL("image/png") };
}`;

async function capture(page: Page): Promise<Buffer> {
  const shot = await page.send("Page.captureScreenshot", { format: "png" });
  const data = (shot.result as { data?: string } | undefined)?.data;
  if (!data) throw new Error("pas de capture");
  return Buffer.from(data, "base64");
}

if (values.check || values.update) {
  const wanted = GUARDED.flatMap(([name, path, then, wide]) =>
    (wide ? [1920, 1440, 1280] : [1440]).flatMap((width) =>
      [false, true].map((dark) => ({
        name: `${name}-${width}-${dark ? "sombre" : "clair"}`,
        path,
        then,
        width,
        dark,
      })),
    ),
  );
  const differ: string[] = [];
  rmSync(DIFFS, { recursive: true, force: true });
  if (values.update) {
    rmSync(BASELINE, { recursive: true, force: true });
    mkdirSync(BASELINE, { recursive: true });
  } else mkdirSync(DIFFS, { recursive: true });
  await bench(
    { chrome: values.chrome as string, scenario: "default", server: ["--clock", String(CLOCK)] },
    async (page) => {
      await page.send("Emulation.setTimezoneOverride", { timezoneId: "Europe/Paris" });
      await page.send("Page.addScriptToEvaluateOnNewDocument", {
        source: `localStorage.setItem('tmrw.locale', 'fr');
          (() => {
            const Real = Date;
            const at = () => ${CLOCK * 1000};
            globalThis.Date = class extends Real {
              constructor(...a) { a.length ? super(...a) : super(at()); }
              static now() { return at(); }
            };
            const still = document.createElement("style");
            still.textContent = "*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }";
            addEventListener("DOMContentLoaded", () => document.head.append(still));
          })()`,
      });
      let live = 0;
      for (const { name, path, then, width, dark } of wanted) {
        if (path.includes("s=sse")) live = Date.now();
        await page.view(width, dark);
        await page.send("Emulation.setEmulatedMedia", {
          features: [
            { name: "prefers-color-scheme", value: dark ? "dark" : "light" },
            { name: "prefers-reduced-motion", value: "reduce" },
          ],
        });
        await page.open(path);
        if (path.includes("s=sse")) await sleep(live + LIVE_MS - Date.now());
        await page.settle(800);
        if (then) {
          await page.eval(then);
          await page.settle(500);
        }
        const png = await capture(page);
        const file = join(BASELINE, `${name}.png`);
        if (values.update) {
          writeFileSync(file, png);
          continue;
        }
        if (!existsSync(file)) {
          differ.push(`${name} : absente de la base`);
          writeFileSync(join(DIFFS, `${name}-new.png`), png);
          continue;
        }
        const url = (b: Buffer) => JSON.stringify(`data:image/png;base64,${b.toString("base64")}`);
        const r = await page.eval<{ count: number; diff?: string }>(
          `(${compare})(${url(readFileSync(file))}, ${url(png)}, ${CHANNEL})`,
        );
        if (r.count >= 0 && r.count <= PIXELS) continue;
        differ.push(`${name} : ${r.count < 0 ? "taille différente" : `${r.count} pixels`}`);
        writeFileSync(join(DIFFS, `${name}-new.png`), png);
        if (r.diff)
          writeFileSync(
            join(DIFFS, `${name}-diff.png`),
            Buffer.from(r.diff.slice(r.diff.indexOf(",") + 1), "base64"),
          );
      }
    },
  );
  if (values.update) {
    const bytes = readdirSync(BASELINE).reduce((n, f) => n + readFileSync(join(BASELINE, f)).length, 0);
    console.log(`ok : ${wanted.length} captures dans ${BASELINE} (${(bytes / 1e6).toFixed(1)} Mo)`);
    process.exit(0);
  }
  const extra = readdirSync(BASELINE).filter((f) => !wanted.some((w) => `${w.name}.png` === f));
  for (const f of extra) differ.push(`${f} : dans la base, plus capturée`);
  if (differ.length) {
    for (const line of differ) console.error(line);
    console.error(
      `${differ.length} écart(s) ; captures et diffs dans ${DIFFS}, \`pnpm shots:update\` si voulu`,
    );
    process.exit(1);
  }
  console.log(`ok : ${wanted.length} captures conformes à la base`);
  process.exit(0);
}

mkdirSync(out, { recursive: true });
await bench({ chrome: values.chrome as string, scenario: "default" }, async (page) => {
  // Les données de démonstration sont en français : l'interface l'est aussi, sinon les deux langues se mêlent.
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: "localStorage.setItem('tmrw.locale', 'fr')",
  });
  if (values.public) {
    for (const width of [1440, 390]) {
      await page.view(width, true);
      for (const [name, path, only] of PUBLIC) {
        await page.open(path);
        await page.settle(1000);
        // `only`: the capture is that block, with a margin, instead of the whole window.
        const clip = only
          ? await page.eval<{ x: number; y: number; width: number; height: number; scale: number }>(
              `(() => { const r = document.querySelector(${JSON.stringify(only)}).getBoundingClientRect();
                return { x: Math.max(0, r.x - 16), y: Math.max(0, r.y - 8), width: Math.min(innerWidth, r.width + 32), height: r.height + 16, scale: 1 }; })()`,
            )
          : undefined;
        const shot = await page.send("Page.captureScreenshot", { format: "png", clip });
        const data = (shot.result as { data?: string } | undefined)?.data;
        if (!data) throw new Error(`pas de capture de ${path}`);
        writeFileSync(join(out, `${name}-${width}.png`), Buffer.from(data, "base64"));
      }
    }
    return;
  }
  for (const dark of [true, false]) {
    for (const width of [375, 1024, 1440]) {
      await page.view(width, dark);
      for (const path of PAGES) {
        await page.open(path);
        await page.settle(1000);
        const name = `${path.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "") || "accueil"}-${width}-${dark ? "sombre" : "clair"}.png`;
        writeFileSync(join(out, name), await capture(page));
      }
    }
  }
});
console.log(`ok : captures dans ${out}`);

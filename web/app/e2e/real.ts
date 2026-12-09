// Parcours du web réel : un daemon `tmrw` construit avec le front (`--features web`), lancé à part sur un dépôt de test
// (HOME et XDG isolés), et Chrome sans tête qui s'y appaire. Chaque page, une fois par largeur : console (garde de
// `bench`), débordement, bandeau « Hors ligne » et délai du premier rendu (le contenu de `main` (ou le fil de session) est là en moins de
// `FIRST_RENDER_MS`). Les pages de session sont celles du snapshot : aucun identifiant du faux daemon.
// Usage : node e2e/real.ts --origin http://127.0.0.1:<port> --code <code de `tmrw web pair`> [--chrome google-chrome]
import { parseArgs } from "node:util";
import { bench, sleep } from "./cdp.ts";
import { overflowing, WIDTHS } from "./probes.ts";

/** What a page may take to show its content, in ms: the stall of the audit was 30 s, a loaded machine adds a few seconds. */
const FIRST_RENDER_MS = 5000;
/** How long the offline banner is watched on a page left alone, in s. */
const IDLE_S = 30;

const { values } = parseArgs({
  options: {
    origin: { type: "string" },
    code: { type: "string" },
    chrome: { type: "string", default: "google-chrome" },
  },
});
if (!values.origin || !values.code) throw new Error("--origin et --code sont requis");

const problems: string[] = [];
await bench(
  {
    chrome: values.chrome as string,
    scenario: "real",
    real: { origin: values.origin, pair: `/pair#${values.code}` },
  },
  async (page) => {
    // Seen at any moment of the page, not only once it is calm: the banner of a stream still opening counts.
    await page.send("Page.addScriptToEvaluateOnNewDocument", {
      source: `window.__offline = false;
        setInterval(() => {
          if ([...document.querySelectorAll(".banner")].some((b) => /^\\s*(Hors ligne|Offline|Tu es hors ligne|You.re offline)/i.test(b.textContent ?? "")))
            window.__offline = true;
        }, 20)`,
    });
    const offline = () => page.eval<boolean>("window.__offline === true");
    const snapshot = await page.eval<{ sessions: { id: string }[] }>(
      "fetch('/api/snapshot').then((r) => r.json())",
    );
    const pages = [
      "/",
      "/sessions",
      "/objectifs",
      "/tickets",
      "/travail",
      "/travail?v=board",
      "/travail?v=timeline",
      "/travail?v=milestones",
      "/travail?v=triage",
      "/capacite",
      "/journal",
      "/pull-requests",
      "/extensions",
      "/reglages",
      "/permissions",
      "/systeme",
      "/nouvelle",
      ...snapshot.sessions.map((s) => `/session?s=${s.id}`),
    ];
    await page.send("Emulation.setLocaleOverride", { locale: "fr-FR" });
    await page.view(1440);
    for (const path of pages) {
      const start = Date.now();
      await page.open(path);
      let first = -1;
      while (Date.now() - start < 40_000) {
        const length = await page.eval<number>(
          "(document.querySelector('main, .sess')?.innerText ?? '').trim().length",
        );
        if (length > 20) {
          first = Date.now() - start;
          break;
        }
        await sleep(50);
      }
      if (process.env.VERBOSE) console.error(`${new Date().toISOString()} ${path} premier rendu ${first} ms`);
      if (first < 0 || first > FIRST_RENDER_MS)
        problems.push(
          `${path} premier rendu ${first < 0 ? "jamais" : `${first} ms`} (> ${FIRST_RENDER_MS} ms)`,
        );
      await page.settle();
      if (await offline()) problems.push(`${path} bandeau « Hors ligne »`);
    }
    for (const width of WIDTHS) {
      await page.view(width);
      for (const path of pages) {
        await page.open(path);
        await page.settle();
        problems.push(...(await overflowing(page, path, width)));
        // Un navigateur en français sur un projet français : pas de texte de développement, pas de mot d'accueil anglais.
        const text = await page.eval<string>("document.body.innerText");
        const dev = /later batch|\[object|undefined/i.exec(text);
        if (dev) problems.push(`${width}px ${path} texte de développement « ${dev[0]} »`);
        if (/^\/(travail|reglages)?$/.test(path) && /\b(Today|Waiting|For you|Evening summary)\b/.test(text))
          problems.push(`${width}px ${path} interface restée en anglais`);
        if (await offline()) problems.push(`${width}px ${path} bandeau « Hors ligne »`);
      }
    }
    await page.view(1440);
    await page.open("/systeme");
    for (let i = 0; i < IDLE_S; i++) {
      await sleep(1000);
      if (await offline()) {
        problems.push(`/systeme bandeau « Hors ligne » après ${i} s au repos`);
        break;
      }
    }
  },
);
for (const line of problems) console.log(line);
console.log(
  problems.length ? `${problems.length} problème(s)` : "ok (console, débordement, hors ligne, premier rendu)",
);
process.exit(problems.length ? 1 : 0);

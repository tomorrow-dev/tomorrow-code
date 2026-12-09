// Captures de référence : chaque page à 375, 1024 et 1440 px, en clair et en sombre, écrites en PNG dans le dossier
// donné (par défaut `shots/`, ignoré par git). Sert à relire une refonte à l'œil et à comparer deux états.
// Avec `--public`, seules les captures de la vitrine (docs/public/screens) : mode sombre, 1440 et 390 px, une langue.
// Usage : node e2e/shots.ts [--out dossier] [--public] [--chrome /usr/bin/google-chrome]
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench, PAGES } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    chrome: { type: "string", default: "google-chrome" },
    out: { type: "string", default: "shots" },
    public: { type: "boolean", default: false },
  },
});
const out = (values.public && values.out === "shots" ? "../../docs/public/screens" : values.out) as string;
/** The showcase: name and page, the same list at each width. */
const PUBLIC: [string, string, string?][] = [
  ["accueil", "/"],
  ["session", "/session?s=sse"],
  ["tableau", "/travail?v=board"],
  ["liste", "/travail?v=list"],
  ["frise", "/travail?v=timeline"],
  ["triage", "/travail?v=list", ".wk-decide"],
  ["sante", "/objectif?o=t2"],
  ["usage", "/capacite"],
];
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
        const shot = await page.send("Page.captureScreenshot", { format: "png" });
        const data = (shot.result as { data?: string } | undefined)?.data;
        if (!data) throw new Error(`pas de capture de ${path}`);
        const name = `${path.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "") || "accueil"}-${width}-${dark ? "sombre" : "clair"}.png`;
        writeFileSync(join(out, name), Buffer.from(data, "base64"));
      }
    }
  }
});
console.log(`ok : captures dans ${out}`);

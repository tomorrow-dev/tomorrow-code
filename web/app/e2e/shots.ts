// Captures de référence : chaque page à 375, 1024 et 1440 px, en clair et en sombre, écrites en PNG dans le dossier
// donné (par défaut `shots/`, ignoré par git). Sert à relire une refonte à l'œil et à comparer deux états.
// Usage : node e2e/shots.ts [--out dossier] [--chrome /usr/bin/google-chrome]
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench, PAGES } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    chrome: { type: "string", default: "google-chrome" },
    out: { type: "string", default: "shots" },
  },
});
const out = values.out as string;
mkdirSync(out, { recursive: true });

await bench({ chrome: values.chrome as string, scenario: "default" }, async (page) => {
  // Les données de démonstration sont en français : l'interface l'est aussi, sinon les deux langues se mêlent.
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: "localStorage.setItem('tmrw.locale', 'fr')",
  });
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

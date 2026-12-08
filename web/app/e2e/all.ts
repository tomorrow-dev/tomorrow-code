// Garde web complète en un seul parcours : une pile (faux daemon aux textes extrêmes qui renvoie tout chaque seconde,
// Vite sur le build préconstruit, Chrome sans tête), une session navigateur, chaque page visitée une fois par largeur.
// Chaque visite relève la console (garde de `bench`), le débordement, le mouvement au repos (à 1440 px, hors tour en
// direct) et, avec `--shots`, une capture. Les sondes sont celles de `overflow.ts` et `rest.ts` (`probes.ts`).
// Ne remplace ni `smoke.ts` (parcours d'usage) ni `errors.ts` (pannes du daemon) : ce sont des bancs ciblés.
// Usage : node e2e/all.ts [--shots dossier] [--chrome /usr/bin/google-chrome]
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench, PAGES } from "./cdp.ts";
import { LIVE, moving, overflowing, REST_WIDTH, WIDTHS } from "./probes.ts";

const { values } = parseArgs({
  options: { chrome: { type: "string", default: "google-chrome" }, shots: { type: "string" } },
});
const shots = values.shots;
if (shots) mkdirSync(shots, { recursive: true });

const overflow: string[] = [];
const rest: string[] = [];
await bench(
  { chrome: values.chrome as string, scenario: "extreme", server: ["--echo", "1000"] },
  async (page) => {
    for (const width of WIDTHS) {
      await page.view(width);
      for (const path of PAGES) {
        await page.open(path);
        await page.settle();
        // At rest first: the scroll below moves the page.
        if (width === REST_WIDTH && path !== LIVE) rest.push(...(await moving(page, path)));
        overflow.push(...(await overflowing(page, path, width)));
        if (shots) {
          const shot = await page.send("Page.captureScreenshot", { format: "png" });
          const data = (shot.result as { data?: string } | undefined)?.data;
          if (!data) throw new Error(`pas de capture de ${path}`);
          const name = `${path.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "") || "accueil"}-${width}-sombre.png`;
          writeFileSync(join(shots, name), Buffer.from(data, "base64"));
        }
      }
    }
  },
);
for (const line of overflow) console.log(line);
for (const line of rest) console.log(line);
const failures = overflow.length + rest.length;
console.log(
  failures
    ? `${overflow.length} débordement(s), ${rest.length} mutation(s) au repos`
    : "ok (console, débordement, repos)",
);
process.exit(failures ? 1 : 0);

// Vitesse perçue : aucun spinner ni squelette ne reste plus de 300 ms sans un mot. Le faux daemon répond avec 900 ms de
// retard : chaque page passe son temps de chargement sur ses placeholders, que la sonde (`probes.ts`) regarde.
// Usage : node e2e/spinners.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, PAGES, sleep } from "./cdp.ts";
import { watchSpinners, wordlessSpinners } from "./probes.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

const found: string[] = [];
await bench(
  { chrome: values.chrome as string, scenario: "default", server: ["--latency", "900"] },
  async (page) => {
    await watchSpinners(page);
    await page.view(1024);
    for (const path of PAGES) {
      await page.open(path);
      await sleep(900);
      found.push(...(await wordlessSpinners(page, path)));
    }
  },
);
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} placeholder(s) sans mot après 300 ms` : "ok");
process.exit(found.length ? 1 : 0);

// DOM au repos : chaque page, une fois chargée, ne doit plus bouger tant que rien ne change. Le faux daemon renvoie
// toutes les sessions et décisions à l'identique toutes les secondes (comme les rafraîchissements du daemon) ;
// toute mutation du DOM pendant `REST_MS` est un clignotement (la sonde est dans `probes.ts`).
// Usage : node e2e/rest.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, PAGES } from "./cdp.ts";
import { LIVE, moving, REST_WIDTH } from "./probes.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

const found: string[] = [];
await bench(
  { chrome: values.chrome as string, scenario: "default", server: ["--echo", "1000"] },
  async (page) => {
    await page.view(REST_WIDTH);
    // `sse` plays a live turn: it moves on purpose.
    for (const path of PAGES.filter((p) => p !== LIVE)) {
      await page.open(path);
      await page.settle();
      found.push(...(await moving(page, path)));
    }
  },
);
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} mutation(s) au repos` : "ok");
process.exit(found.length ? 1 : 0);

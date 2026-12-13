// Débordements : faux daemon aux textes extrêmes + Vite (build préconstruit) + Chrome sans tête (CDP), chaque page à
// 375, 1024 et 1440 px. Échoue si la page défile en largeur, si un élément dépasse de sa boîte ou y est coupé sans
// défilement voulu (la sonde est dans `probes.ts`).
// Usage : node e2e/overflow.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, PAGES } from "./cdp.ts";
import { overflowing, WIDTHS } from "./probes.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

const found: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "extreme" }, async (page) => {
  for (const width of WIDTHS) {
    await page.view(width);
    for (const path of PAGES) {
      await page.open(path);
      await page.settle();
      found.push(...(await overflowing(page, path, width)));
    }
  }
  await page.view(375);
  await page.open("/work?v=board");
  await page.settle();
  const narrow = await page.eval<number>(
    `Math.min(...[...document.querySelectorAll(".wk-board > .wk-col")].map((c) => c.getBoundingClientRect().width))`,
  );
  if (narrow < 240) found.push(`/work 375 px : colonne du tableau écrasée (${Math.round(narrow)} px)`);
  const tab = await page.eval<boolean>(`!!document.querySelector('.tabbar a[href$="/work"]')`);
  if (!tab) found.push("/work 375 px : Travail absent de la barre du bas");
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} débordement(s)` : "ok");
process.exit(found.length ? 1 : 0);

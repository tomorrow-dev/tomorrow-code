// Poussée en direct (plan B7) : un changement côté daemon (un ticket que le pilote réécrit, une décision qu'il dépose)
// apparaît dans la page ouverte en moins d'une seconde, sans rechargement : Travail, Tableau, Accueil (« À toi »).
// Faux daemon `default`, Chrome sans tête.
// Usage : node e2e/live.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, sleep } from "./cdp.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

/** What a change may take to show, in ms. */
const LIVE_MS = 1000;

const found: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "default" }, async (page) => {
  await page.view(1440);
  const shows = async (
    path: string,
    change: (mark: string) => string,
    seen = (mark: string) => `document.body.innerText.includes(${JSON.stringify(mark)})`,
  ) => {
    await page.open(path);
    await page.settle();
    await page.eval(
      "window.__loaded = performance.timeOrigin; window.__you = document.querySelector('.hm-you')?.innerText ?? ''",
    );
    const mark = `Direct ${path} ${Date.now()}`;
    const start = Date.now();
    await fetch(`${page.daemon}${change(encodeURIComponent(mark))}`);
    while (Date.now() - start < 5000) {
      if (await page.eval<boolean>(seen(mark))) break;
      await sleep(20);
    }
    const took = Date.now() - start;
    if (!(await page.eval<boolean>("window.__loaded === performance.timeOrigin")))
      found.push(`${path} : la page s'est rechargée`);
    if (took > LIVE_MS) found.push(`${path} : le changement a mis ${took} ms (> ${LIVE_MS} ms)`);
    else if (process.env.VERBOSE) console.error(`${path} : ${took} ms`);
  };
  for (const path of ["/work", "/work?v=board"])
    await shows(path, (mark) => `/api/__dev/backlog?id=m4n8&title=${mark}`);
  // « À toi » of the home: its line count moves (the new decision may rank below the lines shown).
  await shows(
    "/",
    (mark) => `/api/__dev/decision?title=${mark}`,
    () => "(document.querySelector('.hm-you')?.innerText ?? '') !== window.__you",
  );
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} écart(s)` : "ok");
process.exit(found.length ? 1 : 0);

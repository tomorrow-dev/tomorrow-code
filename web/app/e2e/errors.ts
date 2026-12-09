// Contrat d'erreur : le faux daemon fait répondre 500, 404 et une coupure à chaque route qu'une page appelle ; la page
// ne doit être ni vide ni silencieuse (une carte d'erreur, une bannière ou un toast d'erreur visible).
// Usage : node e2e/errors.ts [--chrome /usr/bin/google-chrome] [--only <morceau de chemin de page>]
import { parseArgs } from "node:util";
import { bench, PAGES, sleep } from "./cdp.ts";

const { values } = parseArgs({
  options: { chrome: { type: "string", default: "google-chrome" }, only: { type: "string", default: "" } },
});
const MODES = ["500", "404", "drop"];
/** Routes that are not loads of a page: the stream of changes and the actions are tested by the other benches; a proof image that does not load just leaves its figure out. */
const SKIPPED = new Set(["/api/events", "/api/commands", "/api/upload", "/api/backlog/proof"]);
/** The offer to install the service reads `/api/system` on every page, in the background: it only matters to Système. */
const OFFER = "/api/system";
/** The language is read from `/api/settings` on every page, in the background (the browser's is the fallback): it only matters to Réglages. */
const LANGUAGE = "/api/settings";

/** Runs in the page: the error messages that stay on screen (card or banner, not the toast that fades) and whether the page is empty. */
const PROBE = `(() => {
  const shown = (el) => el.getClientRects().length > 0 && !el.closest("[hidden]");
  const alerts = [...document.querySelectorAll("[role=alert]:not(#toast)")].filter(shown).map((el) => el.innerText.trim());
  const main = document.querySelector("main.page, main");
  return { alerts: alerts.filter(Boolean), empty: !main || main.innerText.trim().length === 0 };
})()`;

/**
 * The console noise of the failing route, declared as expected to the guard and only for that route: the browser
 * itself logs the failed load. Anything else the page writes in the console still fails the bench.
 */
const allow: RegExp[] = [];
const expect = (route: string) => {
  const r = route.replace(/[.*+?^${}()|[\]\\/]/g, "\\$&");
  allow.length = 0;
  allow.push(
    new RegExp(
      `^(HTTP \\d+ \\S*${r}\\b|requête perdue: .*${r}\\b|log\\.error: Failed to load resource.*${r}\\b)`,
    ),
  );
  allow.push(/^console\.error: Failed to load resource/);
};
let daemon = "";
const fail = (spec: string) => fetch(`${daemon}/api/__dev/fail?spec=${encodeURIComponent(spec)}`);

const found: string[] = [];
let tried = 0;
await bench({ chrome: values.chrome as string, scenario: "default", allow }, async (page) => {
  daemon = page.daemon;
  for (const path of PAGES.filter((p) => p.includes(values.only as string))) {
    allow.length = 0;
    await fail("");
    await page.open(path);
    await page.settle();
    const routes = ((await (await fetch(`${daemon}/api/__dev/hits`)).json()) as string[]).filter(
      (r) => !SKIPPED.has(r),
    );
    for (const route of routes.filter(
      (r) => (r !== OFFER || path === "/systeme") && (r !== LANGUAGE || path.startsWith("/reglages")),
    )) {
      for (const mode of MODES) {
        expect(route);
        await fail(`${route}:${mode}`);
        await page.open(path);
        // The card comes when the request has failed: looked for during eight seconds at most (a loaded machine is slow).
        let seen = await page.eval<{ alerts: string[]; empty: boolean }>(PROBE);
        for (let i = 0; i < 80 && seen.alerts.length === 0; i++) {
          await sleep(100);
          seen = await page.eval<{ alerts: string[]; empty: boolean }>(PROBE);
        }
        tried++;
        if (seen.alerts.length === 0)
          found.push(
            `${path} ${route} ${mode}: ${seen.empty ? "page vide et muette" : "aucun message d'erreur"}`,
          );
      }
    }
  }
  allow.length = 0;
  await fail("");
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} échec(s) sur ${tried} essais` : `ok (${tried} essais)`);
process.exit(found.length ? 1 : 0);

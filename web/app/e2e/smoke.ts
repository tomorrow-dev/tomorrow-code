// Fumée de bout en bout : faux daemon + Vite + Chrome sans tête (CDP), avec la garde console de `bench`.
// Usage : node e2e/smoke.ts [--scenario load] [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, sleep } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    scenario: { type: "string", default: "default" },
    chrome: { type: "string", default: "google-chrome" },
  },
});

await bench(
  { chrome: values.chrome as string, scenario: values.scenario ?? "default", port: 5199 },
  async (page) => {
    const evaluate = (expression: string) => page.eval<unknown>(expression);
    const until = (condition: string) =>
      evaluate(
        `new Promise((done) => { const t0 = Date.now(); const t = setInterval(() => { if (${condition} || Date.now() - t0 > 15000) { clearInterval(t); done(true); } }, 100); })`,
      );
    const navigate = (path: string) => page.open(path);
    await page.view(1440);
    await navigate("/");
    // The first load compiles the client: waits for the menu instead of a fixed delay.
    await until("document.querySelector('.rail .count')?.textContent");
    await sleep(500);
    const rail = String(await evaluate("document.querySelector('.rail')?.innerText ?? ''"));
    console.log(rail.replaceAll("\n", " | "));
    if (!/overview/i.test(rail)) throw new Error("menu absent");
    if (await evaluate("!!document.querySelector('.banner')")) throw new Error("bandeau hors ligne affiché");
    const count = Number(await evaluate("document.querySelector('.nav .count')?.textContent ?? 0"));
    if (count < 1) throw new Error("aucune décision comptée dans le menu");
    await evaluate(
      "document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true }))",
    );
    await sleep(200);
    if (!(await evaluate("!document.querySelector('#palette')?.hidden")))
      throw new Error("la palette ne s'ouvre pas");
    await evaluate(
      "document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))",
    );
    const rows = Number(await evaluate("document.querySelectorAll('.hm-q').length"));
    if (rows < 1) throw new Error("la file T'attend est vide");
    const first = await evaluate("document.querySelector('.hm-q')?.dataset.id");
    await evaluate("document.querySelector('.hm-q [data-act]')?.click()");
    await sleep(450);
    // Under load the next decision takes the freed place, so the count may stay at 7: the first row changes.
    if ((await evaluate("document.querySelector('.hm-q')?.dataset.id")) === first)
      throw new Error("décision non retirée");
    if (!(await evaluate("!!document.querySelector('#toast button')")))
      throw new Error("pas de toast d'annulation");
    await evaluate("document.querySelector('#toast button')?.click()");
    await sleep(450);
    if ((await evaluate("document.querySelector('.hm-q')?.dataset.id")) !== first)
      throw new Error("annulation sans effet");
    await evaluate("document.querySelector('.hm-q')?.click()");
    await sleep(150);
    if (!(await evaluate("!document.querySelector('.drawer-scrim')?.hidden")))
      throw new Error("le tiroir ne s'ouvre pas");
    if (values.scenario === "load") {
      // Heavy load (145 decisions, 120 sessions): the Vue stays bounded whatever the volume.
      await until("document.querySelector('.hm-q') && document.querySelector('.ob-s')");
      const stats = JSON.parse(
        String(
          await evaluate(
            "JSON.stringify({ qr: document.querySelectorAll('.hm-q').length, obs: document.querySelectorAll('.ob-s').length, ob: document.querySelectorAll('.ob').length, nodes: document.getElementsByTagName('*').length })",
          ),
        ),
      ) as { qr: number; obs: number; ob: number; nodes: number };
      console.log("charge", stats);
      if (stats.qr > 7) throw new Error(`T'attend affiche ${stats.qr} lignes (max 7)`);
      if (stats.obs > 6) throw new Error(`Travail affiche ${stats.obs} sessions (max 6)`);
      if (stats.ob > 4) throw new Error(`Travail affiche ${stats.ob} objectifs (max 4)`);
      if (stats.nodes > 1200) throw new Error(`${stats.nodes} nœuds DOM sur la Vue (max 1200)`);
    }
    // Sessions page and the live session page.
    await navigate("/sessions");
    await sleep(1500);
    if (Number(await evaluate("document.querySelectorAll('.ses').length")) < 5)
      throw new Error("la liste des sessions est vide");
    for (const [path, selector, label] of [
      ["/tickets", ".tr", "Tickets"],
      ["/capacite", ".acc .gauge", "Capacité"],
      ["/journal", ".b-kpi", "Journal"],
      ["/pull-requests", ".pr", "Pull requests"],
      ["/livraison?pr=93", ".decide", "Livraison"],
      ["/extensions", ".xr", "Extensions"],
      ["/reglages", ".st-row", "Réglages"],
      ["/systeme", ".host", "Système"],
      ["/nouvelle", ".starter", "Nouvelle session"],
      ["/code?p=tomorrow-code", ".pg-code .tn", "Code"],
      ["/?etat=vide", ".onb .ob-step", "Bienvenue"],
      ["/objectifs?etat=vide", ".empty-big", "Objectifs vide"],
    ] as const) {
      await navigate(path);
      await sleep(500);
      await until(`document.querySelector('${selector}')`);
      if (Number(await evaluate(`document.querySelectorAll('${selector}').length`)) < 1)
        throw new Error(
          `${label} est vide : ${await evaluate('location.href + \' \' + document.querySelector("main")?.outerHTML.slice(0, 300) + document.title + performance.getEntriesByType("resource").slice(-8).map((r) => r.name.slice(-50) + " " + r.responseStatus + " " + Math.round(r.duration)).join(" ; ")')}`,
        );
    }
    await navigate("/objectifs");
    await sleep(1500);
    if (Number(await evaluate("document.querySelectorAll('.oc').length")) < 3)
      throw new Error("la liste des objectifs est vide");
    await navigate("/objectif?o=t2");
    await sleep(1500);
    if (Number(await evaluate("document.querySelectorAll('.tk').length")) < 3)
      throw new Error("l'objectif n'affiche pas ses tickets");
    await navigate("/session?s=sse");
    await sleep(2500);
    if (Number(await evaluate("document.querySelectorAll('.turn').length")) < 2)
      throw new Error("la session n'affiche pas ses tours");
    if (!(await evaluate("!!document.querySelector('details.z')")))
      throw new Error("aucune étape dans le récit");
    // The live turn (deltas over SSE) is checked here too: Chrome delivers the EventSource messages.
    if (!(await evaluate("document.querySelectorAll('.recap').length >= 1")))
      throw new Error("le premier tour n'a pas de bilan");
    const manifest = await fetch("http://127.0.0.1:5199/manifest.webmanifest");
    if (!manifest.ok) throw new Error("manifest absent");
    console.log("ok");
  },
);

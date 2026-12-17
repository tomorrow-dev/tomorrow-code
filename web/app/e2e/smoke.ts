// Fumée de bout en bout : faux daemon + Vite + Chrome sans tête (CDP), avec la garde console de `bench`.
// Usage : node e2e/smoke.ts [--scenario load] [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    scenario: { type: "string", default: "default" },
    chrome: { type: "string", default: "google-chrome" },
  },
});

await bench({ chrome: values.chrome as string, scenario: values.scenario ?? "default" }, async (page) => {
  const evaluate = (expression: string) => page.eval<unknown>(expression);
  const until = (condition: string) =>
    evaluate(
      `new Promise((done) => { const t0 = Date.now(); const t = setInterval(() => { if (${condition} || Date.now() - t0 > 15000) { clearInterval(t); done(true); } }, 100); })`,
    );
  const navigate = async (path: string) => {
    await page.open(path);
    await page.settle();
  };
  await page.view(1440);
  await navigate("/");
  await until("document.querySelector('.rail .count')?.textContent");
  const rail = String(await evaluate("document.querySelector('.rail')?.innerText ?? ''"));
  console.log(rail.replaceAll("\n", " | "));
  // The link of the home (`/`, with or without `?project=`) says the menu is there, whatever the language.
  if (!(await evaluate('!!document.querySelector(\'.rail .nav a[href="/"], .rail .nav a[href^="/?"]\')')))
    throw new Error("menu absent");
  if (await evaluate("!!document.querySelector('.banner')")) throw new Error("bandeau hors ligne affiché");
  const count = Number(await evaluate("document.querySelector('.nav .count')?.textContent ?? 0"));
  if (count < 1) throw new Error("aucune décision comptée dans le menu");
  await evaluate(
    "document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true }))",
  );
  await until("!document.querySelector('#palette')?.hidden");
  if (!(await evaluate("!document.querySelector('#palette')?.hidden")))
    throw new Error("la palette ne s'ouvre pas");
  await evaluate(
    "document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))",
  );
  // « À toi »: the button of a line settles its decision at once, with Undo; the line opens the drawer.
  const act = ".hm-you [data-act]";
  const firstId = () => evaluate(`document.querySelector('${act}')?.dataset.id`);
  if (Number(await evaluate(`document.querySelectorAll('${act}').length`)) < 1)
    throw new Error("le bloc À toi est vide");
  const first = await firstId();
  await evaluate(`document.querySelector('${act}')?.click()`);
  await until(`document.querySelector('${act}')?.dataset.id !== ${JSON.stringify(first)}`);
  // Under load the next decision takes the freed place: the first line changes.
  if ((await firstId()) === first) throw new Error("décision non retirée");
  if (!(await evaluate("!!document.querySelector('#toast button')")))
    throw new Error("pas de toast d'annulation");
  await evaluate("document.querySelector('#toast button')?.click()");
  await until(`document.querySelector('${act}')?.dataset.id === ${JSON.stringify(first)}`);
  if ((await firstId()) !== first) throw new Error("annulation sans effet");
  await evaluate("document.querySelector('.hm-you .ui-row-title')?.click()");
  await until("!document.querySelector('.drawer-scrim')?.hidden");
  if (!(await evaluate("!document.querySelector('.drawer-scrim')?.hidden")))
    throw new Error("le tiroir ne s'ouvre pas");
  if (values.scenario === "load") {
    // Heavy load (145 decisions, 120 sessions): the home stays bounded whatever the volume.
    const stats = JSON.parse(
      String(
        await evaluate(
          "JSON.stringify({ rows: document.querySelectorAll('.pg-view .ui-row').length, nodes: document.getElementsByTagName('*').length })",
        ),
      ),
    ) as { rows: number; nodes: number };
    console.log("charge", stats);
    if (stats.rows > 15) throw new Error(`l'accueil affiche ${stats.rows} lignes (max 15)`);
    if (stats.nodes > 1200) throw new Error(`${stats.nodes} nœuds DOM sur l'accueil (max 1200)`);
  }
  // A skill the agent proposed waits in « À toi », on the home and on Work, with the ticket it was learned on.
  for (const path of ["/", "/work?v=board"]) {
    await navigate(path);
    await until("document.querySelector('.hm-learned .wk-skill')");
    const learned = String(
      await evaluate("document.querySelector('.hm-learned .wk-skill')?.textContent ?? ''"),
    );
    if (!learned.includes("release-checks") || !/appris sur|learned on/.test(learned))
      throw new Error(`« Ce que l'agent a appris » sur ${path} dit « ${learned} »`);
  }
  // « À toi » counts the same everywhere: the rail, and the block of Work (decisions with no ticket included).
  await navigate("/");
  await until("document.querySelector('.nav .count')?.textContent");
  const railCount = Number(await evaluate("document.querySelector('.nav .count')?.textContent ?? 0"));
  await navigate("/work?v=board");
  await until("document.querySelector('.wk-yours-t .muted')");
  const workCount = Number(await evaluate("document.querySelector('.wk-yours-t .muted')?.textContent ?? 0"));
  if (workCount !== railCount)
    throw new Error(`À toi compte ${workCount} sur Travail, ${railCount} dans le menu`);
  // « Décider » walks everything the home counts: « 1 sur N » says the same N as its title.
  await navigate("/");
  await until("document.querySelector('.hm-you .hm-h button')");
  const homeN = Number(
    String(await evaluate("document.querySelector('.hm-you h2')?.textContent ?? ''")).match(/\d+/)?.[0] ?? 1,
  );
  await evaluate("document.querySelector('.hm-you .hm-h button')?.click()");
  await until("document.querySelector('.ds')");
  const walk = String(await evaluate("document.querySelector('.ds-prog .num')?.textContent ?? ''"));
  if (homeN > 1 && !walk.endsWith(` ${homeN}`.replace(" ", " sur ")) && !walk.endsWith(`of ${homeN}`))
    throw new Error(`le parcours dit « ${walk} », l'accueil compte ${homeN}`);
  await evaluate("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
  // Sessions page and the live session page.
  await navigate("/sessions");
  if (Number(await evaluate("document.querySelectorAll('.pg-sessions .ui-row').length")) < 5)
    throw new Error("la liste des sessions est vide");
  for (const [path, selector, label] of [
    ["/autonomy", ".pg-au .au-head", "Autopilot"],
    ["/capacity", ".acc .gauge", "Capacité"],
    ["/journal", ".filters", "Journal"],
    ["/pull-requests", ".pr", "Pull requests"],
    ["/delivery?pr=93", ".decide", "Livraison"],
    ["/extensions", ".xr", "Extensions"],
    ["/settings", ".set-row", "Réglages"],
    ["/settings/permissions", ".perm-tab", "Permissions"],
    ["/settings/system", ".sys-dev", "Système"],
    ["/new", ".starter", "Nouvelle session"],
    ["/code?project=tomorrow-code", ".pg-code .tn", "Code"],
    ["/?state=empty", ".onb .ob-step", "Bienvenue"],
  ] as const) {
    await navigate(path);
    await until(`document.querySelector('${selector}')`);
    if (Number(await evaluate(`document.querySelectorAll('${selector}').length`)) < 1)
      throw new Error(
        `${label} est vide : ${await evaluate('location.href + \' \' + document.querySelector("main")?.outerHTML.slice(0, 300) + document.title + performance.getEntriesByType("resource").slice(-8).map((r) => r.name.slice(-50) + " " + r.responseStatus + " " + Math.round(r.duration)).join(" ; ")')}`,
      );
  }
  await navigate("/session?s=sse");
  if (Number(await evaluate("document.querySelectorAll('.turn').length")) < 2)
    throw new Error("la session n'affiche pas ses tours");
  if (!(await evaluate("!!document.querySelector('details.z')")))
    throw new Error("aucune étape dans le récit");
  // The live turn (deltas over SSE) is checked here too: Chrome delivers the EventSource messages.
  if (!(await evaluate("document.querySelectorAll('.recap').length >= 1")))
    throw new Error("le premier tour n'a pas de bilan");
  const manifest = await fetch(`${page.origin}/manifest.webmanifest`);
  if (!manifest.ok) throw new Error("manifest absent");
  console.log("ok");
});

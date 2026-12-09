// Premier lancement d'un projet : le parcours en trois étapes sur le faux daemon (`--scenario first-run`), à 375 px puis
// à 1440 px. Vérifie le brouillon de roadmap, son acceptation en un geste, le saut d'une étape, la reprise après une
// sortie à mi-parcours, au plus 5 contrôles à l'écran sur mobile (8 sur bureau) et l'absence de débordement.
// Usage : node e2e/first-run.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench } from "./cdp.ts";
import { overflowing } from "./probes.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

const problems: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "first-run" }, async (page) => {
  const evaluate = <T = unknown>(expression: string) => page.eval<T>(expression);
  const until = (condition: string) =>
    evaluate(
      `new Promise((done) => { const t0 = Date.now(); const t = setInterval(() => { if (${condition} || Date.now() - t0 > 15000) { clearInterval(t); done(true); } }, 100); })`,
    );
  const must = async (condition: string, what: string) => {
    await until(condition);
    if (!(await evaluate<boolean>(`!!(${condition})`))) throw new Error(what);
  };
  const controls = () =>
    evaluate<number>("document.querySelectorAll('.first button:not([disabled]), .first input').length");
  const step = () => evaluate<string>("document.querySelector('.first .muted')?.textContent ?? ''");
  const check = async (width: number, max: number, what: string) => {
    const n = await controls();
    if (n > max) problems.push(`${what} : ${n} contrôles à ${width} px (max ${max})`);
    problems.push(...(await overflowing(page, "/demarrer", width)));
  };

  await page.view(375);
  await page.open("/");
  await must("document.querySelector('.first-card')", "la Vue ne propose pas de démarrer le projet");
  await evaluate("document.querySelector('.first-card').click()");
  await must("document.querySelector('.first h1')", "l'écran de premier lancement est absent");
  // Step 1: nothing of the repository is read before "Propose"; then the draft comes from it, and the goal is added.
  if (await evaluate<boolean>("!!document.querySelector('.first-draft')"))
    problems.push("le dépôt est lu avant que la personne ait lancé Proposer");
  await evaluate("document.querySelector('.first-goal button[type=submit]').click()");
  await must("document.querySelectorAll('.first-draft li').length >= 2", "pas de brouillon de roadmap");
  if (!/1 sur 3|1 of 3/.test(await step())) problems.push(`étape 1 attendue, vue : ${await step()}`);
  await check(375, 5, "étape 1");
  await evaluate(
    "(() => { const i = document.querySelector('.first-goal input'); i.value = 'Un site de réservation'; i.dispatchEvent(new Event('input', { bubbles: true })); })()",
  );
  await evaluate("document.querySelector('.first-goal button[type=submit]').click()");
  await must(
    "document.querySelectorAll('.first-draft li').length >= 3",
    "le but n'entre pas dans le brouillon",
  );

  // Leaving halfway: the page is reopened, the step is the same.
  await evaluate("document.querySelector('.first-draft .btn.primary').click()");
  await must("document.querySelector('.first-choices')", "l'acceptation n'ouvre pas l'étape 2");
  await page.open("/demarrer");
  await must("document.querySelector('.first-choices')", "la reprise ne revient pas à l'étape 2");
  if (!/2 sur 3|2 of 3/.test(await step()))
    problems.push(`reprise : étape 2 attendue, vue : ${await step()}`);
  await check(375, 5, "étape 2");

  // Step 2 answered with a new project, step 3 skipped.
  await evaluate("document.querySelectorAll('.first-choices .btn')[1].click()");
  await must("document.querySelectorAll('.first-choices .btn').length === 3", "pas d'étape 3");
  await check(375, 5, "étape 3");
  await page.view(1440);
  await check(1440, 8, "étape 3");
  if (
    !(await evaluate<boolean>(
      "document.querySelectorAll('.first-choices .btn')[1].getAttribute('aria-pressed') === 'true'",
    ))
  )
    problems.push("« Je valide les livraisons » n'est pas présélectionné");
  await evaluate("document.querySelector('.first .first-go').click()");
  await must("location.pathname === '/travail'", "la fin du parcours n'emmène pas sur la page Travail");
  await page.settle();
  if (await evaluate<boolean>("!!document.querySelector('.first-card')"))
    problems.push("la carte de démarrage reste après le parcours");
});
for (const line of problems) console.log(line);
console.log(problems.length ? `${problems.length} problème(s)` : "ok");
process.exit(problems.length ? 1 : 0);

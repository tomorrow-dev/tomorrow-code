// Premier lancement d'un projet : les trois écrans sur le faux daemon (`--scenario first-run`), à 375 px puis à
// 1440 px. Vérifie la phrase, le plan en 5 étapes décochables, le retour à la phrase, l'écran de première victoire
// en attente, au plus 5 contrôles à l'écran sur mobile (8 sur bureau), l'absence de débordement et de jargon.
// Usage : node e2e/first-run.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench } from "./cdp.ts";
import { overflowing } from "./probes.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });
const JARGON = /\b(framing|scoping|pilot|autopilot|objective|slug|node)\b/i;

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
  // A group of exclusive choices (chips, step checks) counts as one control.
  const controls = () =>
    evaluate<number>(
      "document.querySelectorAll('.first button:not([disabled]), .first input, .first textarea, .first a.btn').length - Math.max(0, document.querySelectorAll('.first-steps input').length - 1) - Math.max(0, document.querySelectorAll('.first-chips button').length - 1)",
    );
  const check = async (width: number, max: number, what: string) => {
    const n = await controls();
    if (n > max) problems.push(`${what} : ${n} contrôles à ${width} px (max ${max})`);
    const text = await evaluate<string>("document.querySelector('.first')?.textContent ?? ''");
    if (JARGON.test(text)) problems.push(`${what} : mot interne affiché`);
    problems.push(...(await overflowing(page, "/start", width)));
  };

  await page.view(375);
  await page.open("/");
  await must("document.querySelector('.first-card')", "la Vue ne propose pas de démarrer le projet");
  await evaluate("document.querySelector('.first-card').click()");
  await must("document.querySelector('.first-goal')", "l'écran de la phrase est absent");
  await check(375, 5, "écran 1");
  // A chip fills the box without submitting; a project with code in it shows none, the sentence is typed.
  await evaluate(
    "(() => { const chip = document.querySelector('.first-chips button'); if (chip) return chip.click(); const box = document.querySelector('.first-box textarea'); box.value = 'Une page de réservation'; box.dispatchEvent(new Event('input', { bubbles: true })); })()",
  );
  await must(
    "document.querySelector('.first-box textarea').value.length > 5",
    "l'exemple ne remplit pas la phrase",
  );
  await evaluate("document.querySelector('.first-goal button[type=submit]').click()");
  await must("document.querySelectorAll('.first-steps li').length >= 4", "pas de plan en étapes");
  await check(375, 5, "écran 2");
  // Back to the sentence, which is kept, then the plan again.
  await evaluate("document.querySelector('.first-link').click()");
  await must("document.querySelector('.first-goal')", "« Modifier » ne revient pas à la phrase");
  if (!(await evaluate<boolean>("document.querySelector('.first-box textarea').value.length > 5")))
    problems.push("la phrase n'est pas gardée");
  await evaluate("document.querySelector('.first-goal button[type=submit]').click()");
  await must("document.querySelectorAll('.first-steps li').length >= 4", "pas de plan après modification");
  if ((await evaluate<number>("document.querySelectorAll('.first-steps li').length")) > 5)
    problems.push("plus de 5 étapes au plan");
  await page.view(1440);
  await check(1440, 8, "écran 2 bureau");
  // One step dropped, then "Looks good": the third screen waits for the first result.
  await evaluate("document.querySelector('.first-steps input').click()");
  await evaluate("document.querySelector('.first-go').click()");
  await must("location.search.includes('win=1')", "« C'est bon » n'ouvre pas la première victoire");
  await must("document.querySelector('.first-win')", "l'écran de première victoire est absent");
  await check(1440, 8, "écran 3");
  await page.settle();
});
for (const line of problems) console.log(line);
console.log(problems.length ? `${problems.length} problème(s)` : "ok");
process.exit(problems.length ? 1 : 0);

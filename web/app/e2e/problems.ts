// Remontée d'erreur : une erreur non rattrapée de la page est envoyée au daemon et se retrouve, avec son bouton
// « Signaler », dans la section des problèmes de Système.
// Usage : node e2e/problems.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench } from "./cdp.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });
const MESSAGE = "e2e: erreur provoquée";

// The error is thrown on purpose: the guard sees it as an uncaught exception, declared here and only for this message.
const allow = [new RegExp(MESSAGE)];

const problems: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "default", allow }, async (page) => {
  await page.view(1440);
  await page.open("/sessions");
  await page.settle();
  await page.eval(`setTimeout(() => { throw new Error(${JSON.stringify(MESSAGE)}); }, 0)`);
  // The report goes through the anti-bounce and a POST: given a moment before Système reads the list.
  await page.eval(`new Promise((done) => setTimeout(done, 500))`);
  await page.open("/settings/system");
  await page.settle();
  const probe = `(() => {
    document.querySelector(".set-more-b[aria-expanded='false']")?.click();
    const rows = [...document.querySelectorAll(".set-row")].filter((r) => r.querySelector("a[href*='/issues/new']"));
    return { text: rows.map((r) => r.innerText).join(" "), report: rows.length > 0 };
  })()`;
  let seen = await page.eval<{ text: string; report: boolean }>(probe);
  for (let i = 0; i < 80 && !seen.text.includes(MESSAGE); i++) {
    await new Promise((done) => setTimeout(done, 100));
    seen = await page.eval<{ text: string; report: boolean }>(probe);
  }
  if (!seen.text.includes(MESSAGE)) problems.push("l'erreur provoquée n'est pas dans Système");
  else if (!seen.report) problems.push("la ligne n'a pas de bouton « Signaler »");
});
for (const line of problems) console.log(line);
console.log(problems.length ? `${problems.length} échec(s)` : "ok");
process.exit(problems.length ? 1 : 0);

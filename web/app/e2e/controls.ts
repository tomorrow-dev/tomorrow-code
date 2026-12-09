// Budget de simplicité : faux daemon `default`, Chrome sans tête. Compte les contrôles visibles dans le premier écran de
// chaque vue du travail (hors en-tête de l'app, barre « Dis-moi » et contenu `data-content`) : 5 sur mobile, 8 sur
// bureau. Échoue aussi si un mot de jargon apparaît à l'écran par défaut.
// Usage : node e2e/controls.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench } from "./cdp.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

const VIEWS = [
  "/travail?v=list",
  "/travail?v=board",
  "/travail?v=timeline",
  "/travail?v=milestones",
  "/travail?v=triage",
  "/autonomie",
];
const SIZES = [
  { width: 375, max: 5 },
  { width: 1440, max: 8 },
];
const JARGON = /\b(epic|sprint|story|points?|WIP|swimlane|backlog|triage|velocity)\b/i;

const COUNT = `(() => {
  const sel = 'button, a[href], input, select, textarea, [role="button"], [role="tab"], [role="switch"], [role="combobox"], [tabindex="0"]';
  const seen = [...document.querySelectorAll("main " + sel)].filter((el) => {
    if (el.closest("[data-content], [data-chrome], .rail, .tabbar, .tell, .scrim")) return false;
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && r.top < innerHeight && r.bottom > 0 && r.left < innerWidth;
  });
  return { n: seen.length, names: seen.map((el) => (el.getAttribute("aria-label") || el.textContent || el.tagName).trim().slice(0, 24)) };
})()`;

/** Réglages : un groupe de choix ou un champ à − et + compte pour un contrôle ; la navigation par groupes et « En savoir plus »
 * ne comptent pas (ce sont des liens, comme le rail). La page tient en moins de deux écrans, Avancé replié. */
const COUNT_SETTINGS = `(() => {
  const sel = 'button, a[href], input, select, textarea, [role="switch"]';
  const seen = [...document.querySelectorAll("main " + sel)].filter((el) => {
    if (el.closest(".set-pills, .rail, .tabbar, .tell, .scrim, [data-chrome]") || el.classList.contains("av-more")) return false;
    if (el.closest(".set-adv") && !el.matches("summary")) return false;
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && r.top < innerHeight && r.bottom > 0 && r.left < innerWidth;
  });
  const units = new Set(seen.map((el) => el.closest('[role="radiogroup"], .av-num, .seg, .num-in') ?? el));
  return { n: units.size, h: document.documentElement.scrollHeight, vh: innerHeight };
})()`;

const found: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "default" }, async (page) => {
  for (const size of SIZES) {
    await page.view(size.width);
    for (const path of VIEWS) {
      await page.open(path);
      await page.settle();
      const { n, names } = await page.eval<{ n: number; names: string[] }>(COUNT);
      console.log(`${size.width} ${path}: ${n}/${size.max} (${names.join(", ")})`);
      if (n > size.max) found.push(`${path} à ${size.width} px : ${n} contrôles > ${size.max}`);
      const text = await page.eval<string>(`document.querySelector("main").innerText`);
      const word = JARGON.exec(text);
      if (word) found.push(`${path} à ${size.width} px : le mot « ${word[0]} » à l'écran`);
    }
  }
});
await bench({ chrome: values.chrome as string, scenario: "default" }, async (page) => {
  for (const size of SIZES) {
    await page.view(size.width);
    await page.open("/reglages");
    await page.settle();
    const { n, h, vh } = await page.eval<{ n: number; h: number; vh: number }>(COUNT_SETTINGS);
    console.log(
      `${size.width} /reglages: ${n}/${size.max} contrôles, ${h} px de haut (${(h / vh).toFixed(1)} écrans)`,
    );
    if (n > size.max) found.push(`/reglages à ${size.width} px : ${n} contrôles > ${size.max}`);
    if (h > vh * 2) found.push(`/reglages à ${size.width} px : ${h} px de haut, plus de 2 écrans`);
    const text = await page.eval<string>(`document.querySelector("main").innerText`);
    if (/`|\btmrw (auth|config)\b|[a-z]+_[a-z_]+|\b[a-z]+[A-Z][a-zA-Z]+\b/.test(text))
      found.push(`/reglages à ${size.width} px : du code ou un nom de clé à l'écran`);
  }
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} écart(s)` : "ok");
process.exit(found.length ? 1 : 0);

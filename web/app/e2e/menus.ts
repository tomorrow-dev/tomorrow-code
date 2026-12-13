// Menus d'actions (ADR 0024) : faux daemon `default`, Chrome sans tête. Sur chaque page qui en porte, le clic droit sur le
// premier objet ouvre un menu d'au moins une action, que Échap referme ; sur mobile, l'appui long (500 ms) l'ouvre en
// feuille du bas. Le focus sur la première action n'est vérifié qu'au clavier et à la souris : le doigt levé le déplace. Les objets se trouvent par le gestionnaire délégué de Solid (`$$contextmenu`), sans sélecteur par page.
// Usage : node e2e/menus.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, PAGES, sleep } from "./cdp.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

/** Pages dont un objet au moins doit porter le menu avec le faux daemon `default`. */
const MUST = ["/", "/sessions", "/pull-requests", "/settings/projects", "/session?s=bench"];

const TARGET = `(() => {
  const box = (e) => (e.getBoundingClientRect().height > 0 ? e : [...e.querySelectorAll("*")].find((c) => c.getBoundingClientRect().height > 0));
  const el = [...document.querySelectorAll("main *")].filter((e) => e.$$contextmenu).map(box).find(Boolean);
  if (!el) return null;
  el.scrollIntoView({ block: "center" });
  const r = el.getBoundingClientRect();
  return { x: Math.round(r.left + Math.min(24, r.width / 2)), y: Math.round(r.top + r.height / 2) };
})()`;
const MENU = `(() => {
  const m = document.querySelector('[role="menu"].act-menu');
  return m ? { items: m.querySelectorAll('[role="menuitem"]').length, sheet: m.classList.contains("sheet"), focus: m.contains(document.activeElement) } : null;
})()`;

type Menu = { items: number; sheet: boolean; focus: boolean } | null;
const found: string[] = [];
// Les vues du travail lèvent déjà sur les données du faux daemon (`budget_tokens`, `skills_used`) : défaut hors de ce banc,
// la garde des menus ne doit pas en dépendre.
const allow = [/reading '(budget_tokens|skills_used)'/];
await bench({ chrome: values.chrome as string, scenario: "default", allow }, async (page) => {
  const mouse = (type: string, x: number, y: number) =>
    page.send("Input.dispatchMouseEvent", { type, x, y, button: "right", buttons: 2, clickCount: 1 });
  for (const width of [1440, 375]) {
    await page.view(width);
    await page.send("Emulation.setTouchEmulationEnabled", { enabled: width < 640, maxTouchPoints: 5 });
    for (const path of PAGES.filter((p) => p !== "/session?s=sse")) {
      await page.open(path);
      await page.settle();
      const at = await page.eval<{ x: number; y: number } | null>(TARGET);
      if (!at) {
        if (MUST.includes(path)) found.push(`${path} à ${width} px : aucun objet ne porte de menu`);
        continue;
      }
      if (width > 640) {
        await mouse("mousePressed", at.x, at.y);
        await mouse("mouseReleased", at.x, at.y);
      } else {
        await page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [at] });
        await sleep(700);
        await page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      }
      await sleep(100);
      const m = await page.eval<Menu>(MENU);
      console.log(
        `${width} ${path}: ${m ? `${m.items} action(s)${m.sheet ? ", feuille" : ""}` : "pas de menu"}`,
      );
      if (!m) found.push(`${path} à ${width} px : le menu ne s'ouvre pas`);
      else {
        if (!m.items) found.push(`${path} à ${width} px : menu vide`);
        if (!m.sheet && !m.focus) found.push(`${path} à ${width} px : la première action n'a pas le focus`);
        if (m.sheet !== width < 640)
          found.push(`${path} à ${width} px : feuille du bas attendue sur mobile seulement`);
        await page.send("Input.dispatchKeyEvent", {
          type: "keyDown",
          key: "Escape",
          code: "Escape",
          windowsVirtualKeyCode: 27,
        });
        await sleep(100);
        if (await page.eval<Menu>(MENU)) found.push(`${path} à ${width} px : Échap ne referme pas le menu`);
      }
    }
  }
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} défaut(s) de menu` : "ok");
process.exit(found.length ? 1 : 0);

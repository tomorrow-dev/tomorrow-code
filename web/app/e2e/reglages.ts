// Réglages : captures à 1280, 1440, 1920 et 390 px (dossier --out), et la règle « modifier un réglage ne remonte jamais la
// page, ne perd pas le focus, ne remonte pas la ligne » : trois réglages modifiés en bas de la page.
// Usage : node e2e/reglages.ts [--out /tmp/rg] [--chrome /usr/bin/google-chrome]
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench, sleep } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    chrome: { type: "string", default: "google-chrome" },
    out: { type: "string", default: "/tmp/rg" },
  },
});
const out = values.out as string;
mkdirSync(out, { recursive: true });
const problems: string[] = [];

await bench({ chrome: values.chrome as string, scenario: "default" }, async (page) => {
  for (const lang of ["fr", "en"]) {
    await page.send("Page.addScriptToEvaluateOnNewDocument", {
      source: `localStorage.setItem('tmrw.locale', '${lang}')`,
    });
    for (const width of [1280, 1440, 1920, 390]) {
      await page.view(width, true);
      await page.open("/reglages");
      await page.settle(800);
      const shot = async (name: string, full: boolean) => {
        const r = await page.send("Page.captureScreenshot", { format: "png", captureBeyondViewport: full });
        const data = (r.result as { data?: string } | undefined)?.data;
        if (data) writeFileSync(join(out, `${name}-${lang}-${width}.png`), Buffer.from(data, "base64"));
      };
      await shot("reglages", false);
      await page.eval(`document.querySelector(".set-adv > summary")?.click()`);
      await page.settle(300);
      await shot("avance", true);
      const stat = await page.eval<{ h: number; words: string[] }>(`(() => {
        const bad = [...document.querySelectorAll(".adv-form button, .adv-form b, .pg-set button")].filter((el) => {
          const r = el.getBoundingClientRect();
          return r.width > 0 && el.scrollWidth > el.clientWidth + 1;
        }).map((el) => el.textContent.trim().slice(0, 30));
        return { h: document.documentElement.scrollHeight, words: bad };
      })()`);
      if (stat.words.length)
        problems.push(`${lang} ${width} px : libellés tronqués : ${stat.words.join(", ")}`);
    }
  }

  // Trois réglages modifiés en bas de la page : ni défilement, ni remontage.
  await page.view(1440, true);
  await page.open("/reglages");
  await page.settle(800);
  await page.eval(`document.querySelector(".set-adv > summary")?.click()`);
  await page.settle(300);
  const before = await page.eval<{ ok: boolean; keys: string[] }>(`(() => {
    const rows = [...document.querySelectorAll(".set-adv .av-row")].filter((r) => r.querySelector(".av-sw"));
    const pick = rows.slice(-3);
    pick.forEach((r) => { r.__mark = true; });
    pick[0]?.scrollIntoView({ block: "center" });
    window.scrollTo(0, document.documentElement.scrollHeight - innerHeight - 40);
    return { ok: pick.length === 3, keys: pick.map((r) => r.dataset.key) };
  })()`);
  if (!before.ok) problems.push("pas trois interrupteurs dans Avancé");
  await sleep(300);
  const top0 = await page.eval<number>(`scrollY`);
  for (const key of before.keys) {
    await page.eval(`document.querySelector('[data-key="${key}"] .av-sw').focus()`);
    await page.eval(`document.querySelector('[data-key="${key}"] .av-sw').click()`);
    await page.settle(600);
    const after = await page.eval<{ top: number; same: boolean; focus: boolean }>(`({
      top: scrollY,
      same: document.querySelector('[data-key="${key}"]').__mark === true,
      focus: document.activeElement === document.querySelector('[data-key="${key}"] .av-sw'),
    })`);
    if (Math.abs(after.top - top0) > 1) problems.push(`${key} : la page a bougé (${top0} -> ${after.top})`);
    if (!after.same) problems.push(`${key} : la ligne a été remontée`);
    if (!after.focus) problems.push(`${key} : le focus est perdu`);
  }
});

for (const p of problems) console.log(p);
console.log(problems.length ? `${problems.length} écart(s)` : `ok : captures dans ${out}`);
process.exit(problems.length ? 1 : 0);

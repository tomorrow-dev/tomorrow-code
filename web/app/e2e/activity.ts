// Retour d'action : modifier 3 réglages en bas de la page Réglages ne déplace pas la page (scrollTop inchangé, élément
// gardé dans le DOM, pas de remontage). Faux daemon `default`, Chrome sans tête.
// Usage : node e2e/activity.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, sleep } from "./cdp.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

const SEL = 'main button.sw-btn, main button[role="switch"], main input[type="checkbox"], main select';
const SCROLLED = `[document.scrollingElement, ...document.querySelectorAll("main, .content, [data-scroll]")].filter(Boolean).map((el) => el.scrollTop)`;
const nth = (i: number) => `[...document.querySelectorAll(${JSON.stringify(SEL)})].at(-${i})`;

const found: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "default" }, async (page) => {
  for (const width of [1280, 1440, 1920, 390]) {
    await page.view(width);
    await page.open("/reglages");
    await page.settle();
    const count = await page.eval<number>(`document.querySelectorAll(${JSON.stringify(SEL)}).length`);
    if (count < 3) {
      found.push(`${width} px : moins de 3 réglages à basculer (${count})`);
      continue;
    }
    for (let i = 1; i <= 3; i++) {
      await page.eval(`(() => { ${nth(i)}.scrollIntoView({ block: "end" }); })()`);
      await sleep(200);
      const before = await page.eval<number[]>(`(() => ${SCROLLED})()`);
      const tag = await page.eval<string>(`(() => {
        const el = ${nth(i)};
        el.focus();
        if (el.tagName === "SELECT") { el.selectedIndex = (el.selectedIndex + 1) % el.options.length; el.dispatchEvent(new Event("change", { bubbles: true })); }
        else el.click();
        window.__el = el;
        return el.tagName;
      })()`);
      await sleep(700);
      const after = await page.eval<number[]>(`(() => ${SCROLLED})()`);
      if (JSON.stringify(before) !== JSON.stringify(after))
        found.push(
          `${width} px, réglage ${i} (${tag}) : la page a bougé ${JSON.stringify(before)} -> ${JSON.stringify(after)}`,
        );
      if (!(await page.eval<boolean>("document.contains(window.__el)")))
        found.push(`${width} px, réglage ${i} : l'élément a été remonté (remplacé dans le DOM)`);
    }
    const lines = await page.eval<number>(`document.querySelectorAll(".act-line").length`);
    console.log(`${width} px : ${lines} ligne(s) d'activité`);
  }
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} écart(s)` : "ok");
process.exit(found.length ? 1 : 0);

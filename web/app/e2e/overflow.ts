// Débordements : faux daemon aux textes extrêmes + Vite + Chrome sans tête (CDP), chaque page à 375, 1024 et 1440 px.
// Échoue si la page défile en largeur, si un élément dépasse de sa boîte ou y est coupé sans défilement voulu.
// Usage : node e2e/overflow.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, PAGES, sleep } from "./cdp.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });
const WIDTHS = [375, 1024, 1440];

/**
 * Runs in the page: what overflows, as `selector: scrollWidth > clientWidth` (sideways) or `selector: ↕ scrollHeight >
 * clientHeight` (cut at the bottom). A box that scrolls, a text that ends in `…`, a title clamped on purpose
 * (`line-clamp`) and an output cut at twelve lines with « Afficher tout » are wanted; a `pre` must scroll or wrap.
 */
const PROBE = `(() => {
  const out = [];
  const root = document.scrollingElement;
  if (root.scrollWidth > innerWidth + 1) out.push("page: " + root.scrollWidth + " > " + innerWidth);
  const name = (el) => el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") +
    [...el.classList].slice(0, 3).map((c) => "." + c).join("");
  const path = (el) => [el.parentElement, el].filter(Boolean).map(name).join(" > ");
  for (const el of document.body.querySelectorAll("*")) {
    if (!(el instanceof HTMLElement) || el.closest(".xterm, .cm-editor, svg, [hidden]")) continue;
    if (el.parentElement?.closest("pre")) continue;
    const cs = getComputedStyle(el);
    if (cs.display === "inline" || cs.display === "none" || cs.display === "contents") continue;
    if (el.clientWidth > 0 && el.scrollWidth > el.clientWidth + 1 && !/auto|scroll/.test(cs.overflowX)
        && cs.textOverflow !== "ellipsis")
      out.push(path(el) + ": " + el.scrollWidth + " > " + el.clientWidth);
    // An output cut at twelve lines has its « Afficher tout » under it: cut on purpose too.
    const clamped = (cs.webkitLineClamp !== "none" && cs.webkitLineClamp !== "") || el.matches(".clamp.cut > pre");
    if (el.clientHeight > 0 && el.scrollHeight > el.clientHeight + 2 && /hidden|clip/.test(cs.overflowY)
        && !clamped && el.textContent.trim())
      out.push(path(el) + ": ↕ " + el.scrollHeight + " > " + el.clientHeight);
  }
  return out;
})()`;

const found: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "extreme", port: 5198 }, async (page) => {
  for (const width of WIDTHS) {
    await page.view(width);
    for (const path of PAGES) {
      await page.open(path);
      await sleep(2000);
      // Brings in the lazy sections below the fold.
      await page.eval("window.scrollTo(0, document.body.scrollHeight)");
      await sleep(700);
      const out = await page.eval<string[]>(PROBE);
      if (!Array.isArray(out)) throw new Error(`la sonde n'a pas tourné sur ${path} à ${width} px`);
      for (const line of out) found.push(`${width}px ${path} ${line}`);
    }
  }
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} débordement(s)` : "ok");
process.exit(found.length ? 1 : 0);

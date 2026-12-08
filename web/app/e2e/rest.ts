// DOM au repos : chaque page, une fois chargée, ne doit plus bouger tant que rien ne change. Le faux daemon renvoie
// toutes les sessions et décisions à l'identique toutes les secondes (comme les rafraîchissements du daemon) ;
// toute mutation du DOM pendant 6 s est un clignotement.
// Usage : node e2e/rest.ts [--chrome /usr/bin/google-chrome]
import { parseArgs } from "node:util";
import { bench, PAGES, sleep } from "./cdp.ts";

const { values } = parseArgs({ options: { chrome: { type: "string", default: "google-chrome" } } });

/** Starts recording the mutations, outside the editors and terminals whose caret blinks. */
const WATCH = `(() => {
  const name = (el) => el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") +
    [...el.classList].slice(0, 2).map((c) => "." + c).join("");
  const path = (n) => {
    const el = n instanceof Element ? n : n.parentElement;
    return el ? [el.parentElement, el].filter(Boolean).map(name).join(" > ") : "?";
  };
  window.__moved = new Map();
  new MutationObserver((list) => {
    for (const m of list) {
      const el = m.target instanceof Element ? m.target : m.target.parentElement;
      if (el?.closest(".xterm, .cm-editor, .toast, [aria-live]")) continue;
      // The same value written again does not show.
      if (m.type === "attributes" && m.oldValue === m.target.getAttribute(m.attributeName)) continue;
      if (m.type === "characterData" && m.oldValue === m.target.data) continue;
      const nodes = (list) => [...list].map((n) => n instanceof Element ? name(n) : "#text").join(",");
      const key = m.type + (m.attributeName ? "[" + m.attributeName + "]" : "") + " " + path(m.target) +
        (m.type === "childList" ? " +" + nodes(m.addedNodes) + " -" + nodes(m.removedNodes) : "");
      window.__moved.set(key, (window.__moved.get(key) ?? 0) + 1);
    }
  }).observe(document.body, {
    subtree: true, childList: true, attributes: true, characterData: true,
    attributeOldValue: true, characterDataOldValue: true,
  });
})()`;

const QUIET = `new Promise((done) => {
  let last = performance.now();
  const seen = new MutationObserver(() => { last = performance.now(); });
  seen.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
  const start = performance.now();
  const check = setInterval(() => {
    if ((performance.now() - last > 2000 && !document.querySelector("main.page:empty")) || performance.now() - start > 20000) {
      clearInterval(check);
      seen.disconnect();
      done(true);
    }
  }, 200);
})`;

const found: string[] = [];
await bench(
  { chrome: values.chrome as string, scenario: "default", port: 5197, server: ["--echo", "1000"] },
  async (page) => {
    await page.view(1440);
    // `sse` plays a live turn: it moves on purpose.
    for (const path of PAGES.filter((p) => p !== "/session?s=sse")) {
      await page.open(path);
      await page.eval(QUIET);
      await page.eval(WATCH);
      await sleep(6000);
      const moved = await page.eval<[string, number][]>("[...window.__moved]");
      for (const [what, n] of moved) found.push(`${path} ${what} ×${n}`);
    }
  },
);
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} mutation(s) au repos` : "ok");
process.exit(found.length ? 1 : 0);

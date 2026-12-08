// Sondes partagées des bancs navigateur : débordement et DOM au repos. Chaque banc ciblé (`overflow.ts`, `rest.ts`) et
// le parcours unique (`all.ts`) s'en servent, pour qu'une règle ne vive qu'à un endroit.
import type { Page } from "./cdp.ts";
import { sleep } from "./cdp.ts";

/** Widths at which the overflow is checked. */
export const WIDTHS = [375, 1024, 1440];
/** The width of the rest check: the desktop layout. */
export const REST_WIDTH = 1440;
/** How long a settled page is watched for mutations, in ms (the fake daemon re-sends everything every second). */
export const REST_MS = 6000;
/** The live turn plays on purpose: it moves. */
export const LIVE = "/session?s=sse";

/**
 * Runs in the page: what overflows, as `selector: scrollWidth > clientWidth` (sideways) or `selector: ↕ scrollHeight >
 * clientHeight` (cut at the bottom). A box that scrolls, a text that ends in `…`, a title clamped on purpose
 * (`line-clamp`) and an output cut at twelve lines with « Afficher tout » are wanted; a `pre` must scroll or wrap.
 */
const OVERFLOW = `(() => {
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

/** Scrolls to the bottom (brings in the lazy sections) and returns what overflows, as `<width>px <path> <what>`. */
export async function overflowing(page: Page, path: string, width: number): Promise<string[]> {
  await page.eval("window.scrollTo(0, document.body.scrollHeight)");
  await page.settle();
  const out = await page.eval<string[]>(OVERFLOW);
  if (!Array.isArray(out)) throw new Error(`la sonde n'a pas tourné sur ${path} à ${width} px`);
  return out.map((line) => `${width}px ${path} ${line}`);
}

/** Watches the settled page for `REST_MS` and returns what moved, as `<path> <mutation> ×<n>`. */
export async function moving(page: Page, path: string): Promise<string[]> {
  await page.eval(WATCH);
  await sleep(REST_MS);
  const moved = await page.eval<[string, number][]>("[...window.__moved]");
  return moved.map(([what, n]) => `${path} ${what} ×${n}`);
}

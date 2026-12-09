// Garde de finition : chaque page et état principal du web (faux daemon, scénario « real » aux textes longs, Chrome sans
// tête) à 1280, 1440, 1920 et 390 px, en français, puis à 1440 px en anglais. Une sonde dans la page relève ce qu'un
// œil de designer voit : mot coupé en pleine lettre, texte tronqué sans ellipsis, éléments qui se chevauchent, rangée
// de contrôles de hauteurs différentes, rayons et espacements hors de l'échelle de jetons, contraste < 4,5:1, cibles
// tactiles < 44 px (mobile), champ sans libellé ni placeholder, texte de développement, clé i18n brute, backticks,
// mélange de langues. Rapport JSON et captures annotées dans /tmp/polish/ (`--out` pour un autre dossier).
// Gravité : 3 = défaut qui se voit au premier regard, 2 = défaut net, 1 = écart de système (jetons).
// Sortie 1 si une trouvaille atteint `--fail` (3 par défaut).
// Usage : node e2e/polish.ts [--out /tmp/polish] [--fail 3] [--only <regexp des pages>] [--chrome /usr/bin/google-chrome]
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench, PAGES, type Page, sleep } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    chrome: { type: "string", default: "google-chrome" },
    out: { type: "string", default: "/tmp/polish" },
    fail: { type: "string", default: "3" },
    only: { type: "string" },
  },
});
const out = values.out as string;
const failFrom = Number(values.fail);
/** `--only <regexp>` restricts the run to the matching pages (French passes only): to check a fix without the whole run. */
const only = values.only ? new RegExp(values.only) : null;

/** Desktop widths the person judges on, then the phone. */
const WIDTHS = [1280, 1440, 1920, 390];
/** The English pass: one desktop width is enough to see a string that is missing there. */
const EN_WIDTH = 1440;
/** The pages beyond `PAGES`: usage and code, the 404 and the first step of the guided start. */
const EXTRA = ["/code", "/artifacts", "/en-cours", "/page-qui-n-existe-pas"];
/** The fake daemon has no `/api/artifacts`, and the pages of the `default` scenario (objective, sessions) are absent from `real`. */
const ALLOW = [/HTTP 404 .*\/api\/(artifacts|objective|session)\b/];

interface Finding {
  kind: string;
  severity: number;
  selector: string;
  text: string;
  detail: string;
  rect?: [number, number, number, number];
}

/** Runs in the page: every finding of the page open now. Self-contained (it is sent as source). */
function probe(opts: { mobile: boolean }): Finding[] {
  const found: Finding[] = [];
  const root = document.scrollingElement as HTMLElement;
  const TOKENS = [0, 4, 8, 12, 16, 24, 32];
  const RADII = new Set([0, 4, 6, 8, 10]);
  const skip = ".xterm, .cm-editor, svg, [hidden], script, style";
  const name = (el: Element): string => {
    const own = (e: Element) =>
      e.tagName.toLowerCase() +
      (e.id ? `#${e.id}` : "") +
      [...e.classList]
        .slice(0, 3)
        .map((c) => `.${c}`)
        .join("");
    const up = el.parentElement;
    return up && up !== document.body ? `${own(up)} > ${own(el)}` : own(el);
  };
  const where = (el: Element): [number, number, number, number] => {
    const r = el.getBoundingClientRect();
    return [r.left + scrollX, r.top + scrollY, r.width, r.height];
  };
  const add = (kind: string, severity: number, el: Element, detail: string, text = "") =>
    found.push({
      kind,
      severity,
      selector: name(el),
      text: (text || (el as HTMLElement).innerText || el.textContent || "").trim().slice(0, 60),
      detail,
      rect: where(el),
    });
  const visible = (el: Element): boolean => {
    if (!(el instanceof HTMLElement) || el.closest(skip)) return false;
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility === "hidden") return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const inCode = (el: Element | null) => !!el?.closest("pre, code, kbd, samp, textarea, .mono");

  // The text nodes of the page, outside code and terminals.
  const texts: Text[] = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const el = n.parentElement;
    if (el && (n.textContent ?? "").trim() && visible(el)) texts.push(n as Text);
  }

  // 1. A word on several lines: broken in the middle of its letters.
  for (const node of texts) {
    const el = node.parentElement as HTMLElement;
    if (el.closest("pre")) continue;
    const text = node.textContent ?? "";
    const range = document.createRange();
    for (const m of text.matchAll(/[\p{L}\p{N}]{4,}/gu)) {
      const start = m.index ?? 0;
      range.setStart(node, start);
      range.setEnd(node, start + m[0].length);
      const tops = new Set(
        [...range.getClientRects()].filter((r) => r.width > 0).map((r) => Math.round(r.top / 4)),
      );
      if (tops.size < 2) continue;
      const r = range.getBoundingClientRect();
      found.push({
        kind: "mot-coupé",
        severity: m[0].length > 18 || inCode(el) ? 1 : 3,
        selector: name(el),
        text: m[0],
        detail: `« ${m[0]} » sur ${tops.size} lignes`,
        rect: [r.left + scrollX, r.top + scrollY, r.width, r.height],
      });
    }
  }

  // 2. Text cut without an ellipsis.
  for (const el of document.body.querySelectorAll<HTMLElement>("*")) {
    if (!visible(el) || el.closest("pre")) continue;
    const cs = getComputedStyle(el);
    if (cs.display === "inline" || cs.display === "contents") continue;
    const clamp = cs.webkitLineClamp !== "none" && cs.webkitLineClamp !== "";
    const clipX = /hidden|clip/.test(cs.overflowX);
    const clipY = /hidden|clip/.test(cs.overflowY);
    if (
      clipX &&
      el.scrollWidth > el.clientWidth + 1 &&
      cs.textOverflow !== "ellipsis" &&
      el.textContent?.trim()
    )
      add("tronqué", 2, el, `${el.scrollWidth} > ${el.clientWidth}, sans ellipsis`);
    else if (clipY && !clamp && el.scrollHeight > el.clientHeight + 2 && el.textContent?.trim())
      add("tronqué", 2, el, `↕ ${el.scrollHeight} > ${el.clientHeight}, sans ellipsis`);
  }

  // 3. Siblings whose boxes cover each other, outside what is positioned on purpose.
  for (const parent of document.body.querySelectorAll<HTMLElement>("*")) {
    if (!visible(parent) || parent.children.length < 2 || parent.children.length > 60) continue;
    const kids = [...parent.children].filter((k) => {
      if (!visible(k)) return false;
      const cs = getComputedStyle(k);
      const r = k.getBoundingClientRect();
      return (
        (cs.position === "static" || cs.position === "relative") &&
        cs.display !== "inline" &&
        cs.float === "none" &&
        r.width > 4 &&
        r.height > 4 &&
        !!(k.textContent ?? "").trim()
      );
    });
    for (let i = 0; i < kids.length; i++)
      for (let j = i + 1; j < kids.length; j++) {
        const a = (kids[i] as Element).getBoundingClientRect();
        const b = (kids[j] as Element).getBoundingClientRect();
        const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
        const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        if (w > 3 && h > 3)
          add(
            "chevauchement",
            3,
            kids[j] as Element,
            `recouvre ${name(kids[i] as Element)} de ${Math.round(w)}×${Math.round(h)}`,
          );
      }
  }

  // 4. Controls of one row with different heights.
  const CONTROL =
    "button, a.btn, input:not([type=checkbox]):not([type=radio]):not([type=hidden]), select, textarea, [role=button]";
  const rows = new Map<Element, HTMLElement[]>();
  for (const c of document.body.querySelectorAll<HTMLElement>(CONTROL)) {
    if (!visible(c) || c.closest(".cm-editor") || !c.parentElement) continue;
    rows.set(c.parentElement, [...(rows.get(c.parentElement) ?? []), c]);
  }
  for (const [parent, controls] of rows) {
    if (controls.length < 2) continue;
    const boxes = controls.map((c) => c.getBoundingClientRect());
    for (let i = 1; i < controls.length; i++) {
      const a = boxes[0] as DOMRect;
      const b = boxes[i] as DOMRect;
      const sameRow =
        Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > Math.min(a.height, b.height) / 2;
      if (sameRow && Math.abs(a.height - b.height) > 2 && Math.min(a.height, b.height) > 14)
        add(
          "hauteurs-rangée",
          3,
          controls[i] as Element,
          `${Math.round(b.height)} px contre ${Math.round(a.height)} px pour ${name(controls[0] as Element)} (dans ${name(parent)})`,
        );
    }
  }

  // 5. Radii and spacings off the token scale (a few per selector: this is a system gap, not a bug per element).
  for (const el of document.body.querySelectorAll<HTMLElement>("*")) {
    if (!visible(el)) continue;
    const cs = getComputedStyle(el);
    const radius = cs.borderTopLeftRadius;
    if (radius.endsWith("px")) {
      const v = Number.parseFloat(radius);
      const pill = v >= Math.min(el.offsetWidth, el.offsetHeight) / 2 - 0.5 && v >= 8;
      if (!RADII.has(v) && !pill && v < 99) add("rayon", 1, el, `${radius} hors de 0/4/6/8/10/pilule`);
    }
    for (const prop of [
      "paddingTop",
      "paddingRight",
      "paddingBottom",
      "paddingLeft",
      "rowGap",
      "columnGap",
    ] as const) {
      const raw = cs[prop];
      if (!raw.endsWith("px")) continue;
      const v = Number.parseFloat(raw);
      if (
        v > 0 &&
        v < 49 &&
        !TOKENS.includes(v) &&
        v % 4 !== 0 &&
        el.children.length + (el.textContent?.length ?? 0) > 0
      )
        add("espacement", 1, el, `${prop} ${raw} hors de l'échelle de 4 px`);
    }
  }

  // 6. Contrast of the text, from the computed colors (alpha blended over the backgrounds up the tree).
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const ctx = canvas.getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D;
  const rgba = (css: string): [number, number, number, number] => {
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = "#000";
    ctx.fillStyle = css;
    ctx.fillRect(0, 0, 1, 1);
    const d = ctx.getImageData(0, 0, 1, 1).data;
    return [d[0] as number, d[1] as number, d[2] as number, (d[3] as number) / 255];
  };
  const over = (top: number[], below: number[]): number[] => {
    const a = top[3] as number;
    return [0, 1, 2].map((i) => (top[i] as number) * a + (below[i] as number) * (1 - a)).concat([1]);
  };
  const background = (el: Element): number[] | null => {
    const chain: Element[] = [];
    for (let e: Element | null = el; e; e = e.parentElement) chain.push(e);
    let color: number[] = [255, 255, 255, 1];
    const rootBg = rgba(getComputedStyle(document.documentElement).backgroundColor);
    if (rootBg[3] === 1) color = rootBg;
    else if (getComputedStyle(document.body).backgroundColor !== "rgba(0, 0, 0, 0)")
      color = rgba(getComputedStyle(document.body).backgroundColor);
    for (const e of chain.reverse()) {
      const cs = getComputedStyle(e);
      // A gradient or an image behind the text cannot be read: not judged.
      if (cs.backgroundImage !== "none" && e !== document.body && e !== document.documentElement) return null;
      const bg = rgba(cs.backgroundColor);
      if (bg[3] > 0) color = over(bg, color);
    }
    return color;
  };
  const lum = (c: number[]) => {
    const f = (v: number) => {
      const s = v / 255;
      return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * f(c[0] as number) + 0.7152 * f(c[1] as number) + 0.0722 * f(c[2] as number);
  };
  const seenContrast = new Set<Element>();
  for (const node of texts) {
    const el = node.parentElement as HTMLElement;
    if (seenContrast.has(el) || el.closest(":disabled, [aria-disabled=true], .skel")) continue;
    seenContrast.add(el);
    if (!/[\p{L}\p{N}]/u.test(node.textContent ?? "")) continue;
    const cs = getComputedStyle(el);
    let opacity = 1;
    for (let e: Element | null = el; e; e = e.parentElement) opacity *= Number(getComputedStyle(e).opacity);
    const bg = background(el);
    if (!bg || opacity < 0.2) continue;
    const fg0 = rgba(cs.color);
    const fg = over([fg0[0], fg0[1], fg0[2], fg0[3] * opacity], bg);
    const [l1, l2] = [lum(fg), lum(bg)];
    const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    const size = Number.parseFloat(cs.fontSize);
    const large = size >= 24 || (size >= 18.66 && Number(cs.fontWeight) >= 600);
    if (ratio < (large ? 3 : 4.5))
      add(
        "contraste",
        2,
        el,
        `${ratio.toFixed(2)}:1 (${cs.color} sur rgb(${bg.slice(0, 3).map(Math.round)}))`,
        node.textContent ?? "",
      );
  }

  // 7. Touch targets on the phone.
  if (opts.mobile)
    for (const el of document.body.querySelectorAll<HTMLElement>(
      "a[href], button, input:not([type=hidden]), select, textarea, summary, [role=button], [role=tab]",
    )) {
      if (!visible(el) || el.closest(".cm-editor")) continue;
      const cs = getComputedStyle(el);
      // A link inside a sentence is as big as its line: not a target of its own.
      if (el.tagName === "A" && cs.display === "inline") continue;
      const r = el.getBoundingClientRect();
      if (Math.min(r.width, r.height) < 44)
        add("cible-tactile", 2, el, `${Math.round(r.width)}×${Math.round(r.height)} px`);
    }

  // 8. Fields without a label or without a placeholder.
  for (const el of document.body.querySelectorAll<HTMLInputElement>("input, textarea, select")) {
    if (!visible(el) || el.closest(".cm-editor, .xterm") || el.type === "hidden") continue;
    const labelled =
      el.getAttribute("aria-label") ||
      el.getAttribute("aria-labelledby") ||
      el.title ||
      (el.labels?.length ?? 0) > 0;
    const textual =
      el.tagName === "TEXTAREA" || /^(text|search|email|url|password|number|tel|)$/.test(el.type);
    if (!labelled && !el.placeholder)
      add("champ-sans-libellé", 3, el, "ni libellé, ni aria-label, ni placeholder");
    else if (textual && el.tagName !== "SELECT" && !el.value && !el.placeholder)
      add("champ-sans-placeholder", 3, el, "vide, sans placeholder");
  }

  // 9. Development text, raw keys, backticks.
  const KEYS =
    /\b(?:ac|accounts|app|artifacts|ask|att|autopilot|bulk|cap|cmp|code|composer|ctx|daemon|dash|decide|delivery|doc|done|drawer|empty|err|eve|ext|first|flow|goal|goals|health|home|journal|kb|keys|kpi|lot|lots|lvl|nav|new|nosource|np|onb|page|pair|palette|per|plan|progress|prs|push|queue|quota|rec|repos|rm|service|session|sessions|set|settings|st|state|sys|tag|tell|theme|tickets|toast|tour|triage|uy|view|wk|work)\.[a-z][a-zA-Z0-9_]*(?:\.[a-zA-Z0-9_]+)*\b/;
  const DEV =
    /\b(?:later batch|TODO|FIXME|XXX|lorem ipsum|TBD|undefined|\[object Object\]|NaN|null)\b|\{\{|\}\}/i;
  for (const node of texts) {
    const el = node.parentElement as HTMLElement;
    if (inCode(el)) continue;
    const text = node.textContent ?? "";
    const key = KEYS.exec(text);
    const dev = DEV.exec(text);
    if (key && !/\.(tsx?|jsx?|json|md|rs|toml|css|html|yml|yaml|lock|sh)\b/.test(key[0]))
      add("clé-brute", 3, el, `« ${key[0]} »`, text);
    if (dev) add("texte-de-dev", 3, el, `« ${dev[0]} »`, text);
    if (text.includes("`")) add("backticks", 3, el, "chaîne en backticks affichée telle quelle", text);
    const snake = /\b[a-z]{2,}(?:_[a-z]{2,})+\b/.exec(text);
    if (snake) add("nom-de-clé", 2, el, `« ${snake[0]} »`, text);
  }

  // 10. Two languages on one screen: the words that exist in only one of them, per text, against the page.
  const FR = new Set(
    "le la les des une un pour avec dans est pas sur vos votre ton tes sont qui que du au aux cette ces tout par ou et ne se vous tu je nous ça mais plus aucun aucune sans chez entre depuis lors puis donc ici voir tous toutes sera ont été êtes fait faire".split(
      " ",
    ),
  );
  const EN = new Set(
    "the and for with your you this that are from will can has have been which when where into about of to is it not all or by on an be as at we our their its was were".split(
      " ",
    ),
  );
  const score = (text: string) => {
    let fr = 0;
    let en = 0;
    for (const w of text.toLowerCase().match(/[\p{L}']+/gu) ?? []) {
      if (FR.has(w) && !EN.has(w)) fr++;
      else if (EN.has(w) && !FR.has(w)) en++;
    }
    return { fr, en };
  };
  const page = score(
    texts
      .filter((t) => !inCode(t.parentElement))
      .map((t) => t.textContent)
      .join(" "),
  );
  const dominant = page.fr >= page.en ? "fr" : "en";
  if (page.fr + page.en > 0)
    for (const node of texts) {
      const el = node.parentElement as HTMLElement;
      if (inCode(el) || el.closest(".msg, .md, .turn, .prose, [data-user]")) continue;
      const s = score(node.textContent ?? "");
      const here = s.fr > s.en ? "fr" : s.en > s.fr ? "en" : "";
      if (here && here !== dominant && s.fr + s.en >= 2)
        add("langue-mêlée", 2, el, `texte ${here} dans un écran ${dominant}`, node.textContent ?? "");
    }

  // The page itself: a sideways scroll is always a defect.
  if (root.scrollWidth > innerWidth + 1)
    found.push({
      kind: "défilement-latéral",
      severity: 3,
      selector: "page",
      text: "",
      detail: `${root.scrollWidth} > ${innerWidth}`,
    });
  return found;
}

const SEVERITY_LABEL: Record<number, string> = { 3: "visible", 2: "net", 1: "système" };

interface Group {
  kind: string;
  severity: number;
  selector: string;
  detail: string;
  text: string;
  count: number;
  where: string[];
}
const groups = new Map<string, Group>();
const shotsTaken: string[] = [];

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

/** `settle`, tried again when a navigation (a redirect) destroys the page under its probe. */
async function calm(page: Page, quiet?: number): Promise<void> {
  for (let tries = 1; ; tries++) {
    try {
      return await page.settle(quiet);
    } catch (e) {
      if (tries >= 3) throw e;
      await sleep(500);
    }
  }
}

/** Draws the numbered boxes of the findings of the page open now, takes the capture and removes them. */
async function annotated(page: Page, file: string, list: Finding[]): Promise<void> {
  const boxes = list.filter((f) => f.rect && f.severity >= 2).slice(0, 25);
  if (!boxes.length) return;
  await page.eval(`(() => {
    const layer = document.createElement("div");
    layer.id = "__polish";
    layer.style.cssText = "position:absolute;left:0;top:0;width:0;height:0;z-index:2147483647;pointer-events:none";
    ${JSON.stringify(boxes.map((f, i) => ({ n: i + 1, r: f.rect, s: f.severity })))}.forEach((b) => {
      const d = document.createElement("div");
      d.style.cssText = "position:absolute;outline:2px solid " + (b.s === 3 ? "#ff2d55" : "#ffb020") + ";outline-offset:1px;left:" + b.r[0] + "px;top:" + b.r[1] + "px;width:" + b.r[2] + "px;height:" + b.r[3] + "px";
      const t = document.createElement("span");
      t.textContent = b.n;
      t.style.cssText = "position:absolute;left:-2px;top:-14px;font:700 10px/12px monospace;background:#ff2d55;color:#fff;padding:0 3px";
      d.append(t);
      layer.append(d);
    });
    document.body.append(layer);
  })()`);
  const height = await page.eval<number>("Math.min(document.scrollingElement.scrollHeight, 4000)");
  const width = await page.eval<number>("innerWidth");
  const shot = await page.send("Page.captureScreenshot", {
    format: "png",
    captureBeyondViewport: true,
    clip: { x: 0, y: 0, width, height, scale: 1 },
  });
  const data = shot.result?.data;
  if (data) {
    writeFileSync(join(out, file), Buffer.from(data, "base64"));
    shotsTaken.push(file);
    writeFileSync(
      join(out, `${file}.json`),
      JSON.stringify(
        boxes.map((f, i) => ({ n: i + 1, ...f })),
        null,
        1,
      ),
    );
  }
  await page.eval('document.getElementById("__polish")?.remove()');
}

function record(list: Finding[], path: string, width: number, lang: string): void {
  for (const f of list) {
    // One line per (kind, selector, detail without numbers): the same defect on ten rows is one finding.
    const key = `${f.kind}|${f.selector}|${f.detail.replace(/[0-9.]+/g, "#")}|${f.kind === "mot-coupé" ? f.text : ""}`;
    const g = groups.get(key) ?? {
      kind: f.kind,
      severity: f.severity,
      selector: f.selector,
      detail: f.detail,
      text: f.text,
      count: 0,
      where: [],
    };
    g.count++;
    const spot = `${path}@${width}${lang === "en" ? "/en" : ""}`;
    if (!g.where.includes(spot)) g.where.push(spot);
    groups.set(key, g);
  }
}

/** The pages of one pass: the client's own list, the extras and the item sheet read from the work page. */
async function visit(page: Page, widths: number[], lang: string) {
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `localStorage.setItem("tmrw.locale", ${JSON.stringify(lang)})`,
  });
  await page.view(1440);
  await page.open("/travail");
  await calm(page);
  const item = await page.eval<string | null>(
    `document.querySelector('a[href*="item="]')?.getAttribute("href") ?? null`,
  );
  const snapshot = await page.eval<{ sessions: { id: string }[] }>(
    "fetch('/api/snapshot').then((r) => r.json())",
  );
  const own = PAGES.filter((p) => !/^\/(session|objectif)\?/.test(p));
  const pages = [
    ...new Set([
      ...own,
      ...EXTRA,
      ...(item ? [item] : []),
      ...snapshot.sessions.map((s) => `/session?s=${s.id}`),
    ]),
  ];
  for (const width of widths) {
    await page.view(width);
    for (const path of only ? pages.filter((p) => only.test(p)) : pages) {
      await page.open(path);
      await calm(page);
      // Scrolled to the bottom and back: the lazy sections are in.
      await page.eval("window.scrollTo(0, document.body.scrollHeight)");
      await calm(page, 200);
      await page.eval("window.scrollTo(0, 0)");
      const list = await page.eval<Finding[]>(`(${probe})(${JSON.stringify({ mobile: width < 640 })})`);
      if (!Array.isArray(list)) throw new Error(`la sonde n'a pas tourné sur ${path} à ${width} px`);
      record(list, path, width, lang);
      const slug = path.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "") || "accueil";
      await annotated(page, `${slug}-${width}${lang === "en" ? "-en" : ""}.png`, list);
    }
  }
}

// The real scenario: one project framed from a backlog file, titles of 200 characters.
await bench(
  { chrome: values.chrome as string, scenario: "real", server: ["--echo", "1000"], allow: ALLOW },
  async (page) => {
    await visit(page, WIDTHS, "fr");
  },
);
await bench(
  { chrome: values.chrome as string, scenario: "real", server: ["--echo", "1000"], allow: ALLOW },
  async (page) => {
    await visit(page, [EN_WIDTH], "en");
  },
);
// The first step of the guided start has its own scenario.
if (!only || only.test("/demarrer"))
  await bench({ chrome: values.chrome as string, scenario: "first-run" }, async (page) => {
    await page.send("Page.addScriptToEvaluateOnNewDocument", {
      source: 'localStorage.setItem("tmrw.locale", "fr")',
    });
    for (const width of WIDTHS) {
      await page.view(width);
      await page.open("/demarrer");
      await calm(page);
      const list = await page.eval<Finding[]>(`(${probe})(${JSON.stringify({ mobile: width < 640 })})`);
      record(list, "/demarrer", width, "fr");
      await annotated(page, `demarrer-${width}.png`, list);
    }
  });

const findings = [...groups.values()].sort(
  (a, b) => b.severity - a.severity || b.where.length - a.where.length || b.count - a.count,
);
const bySeverity = (s: number) => findings.filter((f) => f.severity === s);
writeFileSync(
  join(out, "report.json"),
  JSON.stringify(
    {
      generated: new Date().toISOString(),
      summary: Object.fromEntries([3, 2, 1].map((s) => [SEVERITY_LABEL[s], bySeverity(s).length])),
      screenshots: shotsTaken,
      findings,
    },
    null,
    1,
  ),
);
for (const f of findings.filter((x) => x.severity >= 2)) {
  console.log(
    `[${SEVERITY_LABEL[f.severity]}] ${f.kind} ${f.selector} ${f.detail}${f.text ? ` « ${f.text} »` : ""} (${f.where.length} écran(s), ex. ${f.where[0]})`,
  );
}
const blocking = findings.filter((f) => f.severity >= failFrom);
console.log(
  `${bySeverity(3).length} visible(s), ${bySeverity(2).length} net(s), ${bySeverity(1).length} de système, rapport : ${join(out, "report.json")}`,
);
process.exit(blocking.length ? 1 : 0);

// Forme d'un vrai projet : faux daemon `real` (16 cartes de cadrage titrées comme leur type, 12 éléments en attente de
// 200 caractères, projet à source `backlog_file`, interface française), Chrome sans tête, accueil et pages voisines à
// 390 et 1440 px. Échoue si une carte porte le nom de son type (« framing »), si le bloc « en attente » dépasse 4 lignes
// visibles, si un texte de développement (« later batch ») apparaît, ou si l'interface reste en anglais.
// Usage : node e2e/shape.ts [--chrome /usr/bin/google-chrome] [--shots dossier]
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench } from "./cdp.ts";
import { overflowing } from "./probes.ts";

const { values } = parseArgs({
  options: { chrome: { type: "string", default: "google-chrome" }, shots: { type: "string" } },
});
if (values.shots) mkdirSync(values.shots, { recursive: true });

const PAGES = ["/", "/travail", "/sessions", "/reglages", "/settings", "/inexistante"];
const KINDS = /^(framing|scoping|delivery|budget|drift|trust|permission|question)$/i;
const DEV_TEXT = /later batch|arrives in a later|lorem ipsum|undefined|\[object/i;
const ENGLISH = /\b(Today|Waiting|For you|Evening summary|What needs doing)\b/;
const MAX_WAITING_LINES = 4;

const PROBE = `(() => {
  const text = (document.querySelector("main") ?? document.body).innerText;
  const lines = text.split("\\n").map((l) => l.trim()).filter(Boolean);
  const ul = document.querySelector(".eve-waiting");
  let waiting = 0;
  if (ul) {
    const lh = parseFloat(getComputedStyle(ul.querySelector("li") ?? ul).lineHeight) || 20;
    waiting = Math.round(ul.getBoundingClientRect().height / lh);
  }
  return { lines, waiting, lang: document.documentElement.lang, all: document.body.innerText };
})()`;

// Une décision de cadrage ouverte : chaque question montre toutes ses réponses (2 à 4) plus « Autre… », la recommandée
// présélectionnée et marquée au-dessus de son texte, jamais cassée dans une colonne étroite.
const QUESTIONS = `(() => {
  const groups = [...document.querySelectorAll(".qz")].map((qz) => {
    const labels = [...qz.querySelectorAll("label")];
    const rec = qz.querySelector(".rec");
    const text = qz.querySelector(".qz-x");
    const lh = rec ? parseFloat(getComputedStyle(rec).lineHeight) || 16 : 16;
    return {
      labels: labels.length,
      checked: qz.querySelectorAll("input:checked").length,
      recChecked: !!rec?.closest("label")?.querySelector("input:checked"),
      recLines: rec ? Math.round(rec.getBoundingClientRect().height / lh) : 0,
      recs: qz.querySelectorAll(".rec").length,
      wide: text ? text.getBoundingClientRect().width / (text.closest("label")?.getBoundingClientRect().width || 1) : 0,
      free: labels.some((l) => /Autre|Other/.test(l.textContent || "")),
    };
  });
  return groups;
})()`;

const found: string[] = [];
await bench({ chrome: values.chrome as string, scenario: "real" }, async (page) => {
  for (const width of [390, 1440]) {
    await page.view(width);
    for (const path of PAGES) {
      await page.open(path);
      await page.settle();
      const seen = await page.eval<{ lines: string[]; waiting: number; lang: string; all: string }>(PROBE);
      const where = `${path} à ${width} px`;
      if (seen.lang !== "fr") found.push(`${where} : langue « ${seen.lang} » au lieu de fr`);
      const kind = seen.lines.find((l) => KINDS.test(l));
      if (kind) found.push(`${where} : une carte est titrée comme son type (« ${kind} »)`);
      const dev = DEV_TEXT.exec(seen.all);
      if (dev) found.push(`${where} : texte de développement « ${dev[0]} »`);
      const en = ENGLISH.exec(seen.all);
      if (en) found.push(`${where} : « ${en[0]} » en anglais`);
      if (seen.waiting > MAX_WAITING_LINES)
        found.push(`${where} : le bloc en attente fait ${seen.waiting} lignes (> ${MAX_WAITING_LINES})`);
      found.push(...(await overflowing(page, path, width)));
      if (values.shots) {
        const shot = await page.send("Page.captureScreenshot", { format: "png" });
        const data = (shot.result as { data?: string } | undefined)?.data;
        if (data) {
          const name = `${path.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "") || "accueil"}-${width}.png`;
          writeFileSync(join(values.shots as string, name), Buffer.from(data, "base64"));
        }
      }
    }
    await page.open("/");
    await page.settle();
    await page.eval(`document.querySelector('[data-id="framing-0"] button')?.click()`);
    await page.settle();
    const groups =
      await page.eval<
        {
          labels: number;
          checked: number;
          recChecked: boolean;
          recLines: number;
          recs: number;
          wide: number;
          free: boolean;
        }[]
      >(QUESTIONS);
    const where = `cadrage à ${width} px`;
    if (groups.length < (width < 640 ? 1 : 4))
      found.push(`${where} : ${groups.length} question(s) affichée(s)`);
    for (const g of groups) {
      if (g.labels < 3) found.push(`${where} : une question n'a que ${g.labels - 1} réponse(s)`);
      if (g.checked !== 1 || !g.recChecked) found.push(`${where} : la recommandée n'est pas présélectionnée`);
      if (g.recs !== 1) found.push(`${where} : ${g.recs} marques « Recommandé » dans une question`);
      if (g.recLines > 1) found.push(`${where} : « Recommandé » passe sur ${g.recLines} lignes`);
      if (g.wide < 0.5)
        found.push(`${where} : le texte d'une réponse n'a que ${Math.round(g.wide * 100)} % de la largeur`);
      if (!g.free) found.push(`${where} : pas de réponse « Autre… »`);
    }
    found.push(...(await overflowing(page, "cadrage", width)));
  }
});
for (const line of found) console.log(line);
console.log(found.length ? `${found.length} écart(s)` : "ok");
process.exit(found.length ? 1 : 0);

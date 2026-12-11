// Lint de design : rend la dérive de l'interface impossible. Lancé par `pnpm check`, code de sortie 1 à la
// première règle enfreinte.
//
// Règles : tailles de police sur l'échelle, variables CSS définies, z-index en jetons `--z-*`, marges et
// espacements en multiples de 4 px, pas de `style=` en dur, pas d'ancienne route française, pas de texte visible
// hors `t(...)`/`say(...)`, mêmes clés en français et en anglais dans chaque catalogue, clés construites par gabarit
// (`t(`lvl.${…}`)`) présentes dans les catalogues.
//
// L'existant est figé dans `design-baseline.json` (règle → fichier → nombre d'écarts tolérés). Ce compte ne peut
// que baisser : au-dessus, le lint échoue ; en dessous aussi, tant que la base n'est pas resserrée. Pour la
// réduire, corrige des écarts d'un fichier (`node scripts/design-lint.ts --all` les liste tous), puis
// `node scripts/design-lint.ts --shrink` abaisse les comptes et retire les fichiers à zéro. `--shrink` ne monte
// jamais un compte : un nouvel écart se corrige, il ne s'ajoute pas à la base.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";
import ts from "typescript";

const ROOT = join(import.meta.dirname, "..");
const SRC = join(ROOT, "src");
const BASELINE = join(import.meta.dirname, "design-baseline.json");

type Rule = { id: string; fix: string };
const RULES = {
  fontSize: { id: "font-size", fix: "var(--fs*) ou 12/13/14/16/20/24px" },
  undefinedVar: {
    id: "undefined-var",
    fix: "définir la variable dans styles.css ou utiliser un jeton existant",
  },
  zIndex: { id: "z-index", fix: "var(--z-base|sticky|panel|modal|menu|toast)" },
  spacing: { id: "spacing", fix: "un multiple de 4 px (0, 1px et 2px tolérés) ou var(--sp-*)" },
  inlineStyle: { id: "inline-style", fix: "une classe CSS ; style= ne porte que des valeurs calculées" },
  frenchRoute: {
    id: "french-route",
    fix: "la route ou le paramètre anglais (voir MOVED dans shell/Shell.tsx)",
  },
  jsxText: { id: "jsx-text", fix: "passer le texte par t(...) ou say(...)" },
  i18nKeys: { id: "i18n-keys", fix: "ajouter la clé dans l'autre langue" },
  templateKeys: {
    id: "i18n-template",
    fix: "ajouter la clé aux catalogues, ou ne pas appeler t(...) sans valeur",
  },
} satisfies Record<string, Rule>;

type Hit = { file: string; line: number; rule: Rule; detail: string };
const hits: Hit[] = [];
const report = (file: string, line: number, rule: Rule, detail: string) =>
  hits.push({ file: relative(ROOT, file), line, rule, detail });

function walk(dir: string, out: string[] = []): string[] {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name !== "gen") walk(p, out);
    } else out.push(p);
  }
  return out;
}

const files = walk(SRC);
const cssFiles = files.filter((f) => f.endsWith(".css"));
const tsxFiles = files.filter((f) => f.endsWith(".tsx"));
const tsFiles = files.filter((f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f));

const lineAt = (text: string, index: number) => text.slice(0, index).split("\n").length;

// ---------- CSS ----------

const stripComments = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, " "));
const sources = new Map(cssFiles.map((f) => [f, stripComments(readFileSync(f, "utf8"))]));

const defined = new Set<string>();
for (const css of sources.values())
  for (const m of css.matchAll(/(--[\w-]+)\s*:/g)) defined.add(m[1] as string);
// Variables posées depuis le code (`style={{ "--w": … }}`, `setProperty("--w", …)`).
for (const f of tsFiles)
  for (const m of readFileSync(f, "utf8").matchAll(/["'](--[\w-]+)["']/g)) defined.add(m[1] as string);

const FONT_PX = new Set([12, 13, 14, 16, 20, 24]);
const FONT_OK = /^(var\(--(fs|text)[\w-]*\)|inherit|0|1em|100%)$/;
const SPACING = /^(margin|padding|gap|row-gap|column-gap)(-[\w-]+)?$/;

function fontSizeOk(value: string): boolean {
  if (FONT_OK.test(value)) return true;
  const px = /^(\d+)px$/.exec(value);
  return px !== null && FONT_PX.has(Number(px[1]));
}

for (const [file, css] of sources) {
  for (const m of css.matchAll(/([-\w]+)\s*:\s*([^;{}]+)(?=[;}])/g)) {
    const prop = (m[1] as string).toLowerCase();
    const value = (m[2] as string).replace(/!important/, "").trim();
    const line = lineAt(css, m.index);
    for (const v of value.matchAll(/var\((--[\w-]+)\s*\)/g))
      if (!defined.has(v[1] as string)) report(file, line, RULES.undefinedVar, v[1] as string);
    if (prop === "font-size" && !fontSizeOk(value)) report(file, line, RULES.fontSize, value);
    if (prop === "font") {
      const size = value.replace(/\/\s*\S+/, "").match(/(\d*\.?\d+)(px|rem|em)\b/);
      if (size && !fontSizeOk(size[0])) report(file, line, RULES.fontSize, `font: ${value}`);
    }
    if (prop === "z-index" && !/var\(--z-/.test(value)) report(file, line, RULES.zIndex, value);
    if (SPACING.test(prop)) {
      const off = [...value.matchAll(/(?<![\w.-])-?(\d*\.?\d+)px\b/g)].some((px) => {
        const n = Number(px[1]);
        return n % 4 !== 0 && n !== 1 && n !== 2;
      });
      if (off) report(file, line, RULES.spacing, `${prop}: ${value}`);
    }
  }
}

// ---------- TSX ----------

const shell = readFileSync(join(SRC, "shell", "Shell.tsx"), "utf8");
const moved = /const MOVED[^=]*=\s*\{([\s\S]*?)\};/.exec(shell)?.[1] ?? "";
const OLD_ROUTES = [...moved.matchAll(/"(\/[^"]+)":/g)].map((m) => m[1] as string);
const OLD_PARAMS = [
  "etat",
  "vue",
  "projet",
  "onglet",
  "filtre",
  "periode",
  "element",
  "fichier",
  "recherche",
];
const oldRoute = (url: string) =>
  OLD_ROUTES.find(
    (r) => url === r || url.startsWith(`${r}/`) || url.startsWith(`${r}?`) || url.startsWith(`${r}#`),
  ) ?? OLD_PARAMS.find((p) => new RegExp(`[?&]${p}=`).test(url));

const HARD_STYLE = /(?<![\w$}])\d*\.?\d+(px|rem|em)\b|#[0-9a-f]{3,8}\b|\b(rgba?|hsla?|oklch|oklab)\(/i;
const LETTER = /\p{L}/u;
const TEXT_ATTRS = new Set(["title", "placeholder", "aria-label", "alt"]);

/** The literal text of a string or template argument, `${…}` replaced by nothing. */
function literal(node: ts.Node): string | undefined {
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (ts.isTemplateExpression(node))
    return node.head.text + node.templateSpans.map((s) => s.literal.text).join("");
  return undefined;
}

for (const file of tsxFiles) {
  const text = readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const at = (node: ts.Node) => sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1;
  const visit = (node: ts.Node): void => {
    if (ts.isJsxText(node)) {
      const t = node.text.trim();
      if (LETTER.test(t)) report(file, at(node), RULES.jsxText, JSON.stringify(t.slice(0, 40)));
    } else if (ts.isJsxAttribute(node)) {
      const name = node.name.getText(sf);
      const init = node.initializer;
      if (name === "style" && init && HARD_STYLE.test(init.getText(sf)))
        report(file, at(node), RULES.inlineStyle, init.getText(sf).replace(/\s+/g, " ").slice(0, 60));
      if (TEXT_ATTRS.has(name) && init) {
        const value = ts.isStringLiteral(init)
          ? init.text
          : ts.isJsxExpression(init) && init.expression
            ? literal(init.expression)
            : undefined;
        if (value !== undefined && LETTER.test(value))
          report(file, at(node), RULES.jsxText, `${name}="${value}"`);
      }
    } else if (ts.isJsxExpression(node) && node.expression && ts.isJsxElement(node.parent)) {
      const value = literal(node.expression);
      if (value !== undefined && LETTER.test(value))
        report(file, at(node), RULES.jsxText, JSON.stringify(value));
    }
    if (ts.isCallExpression(node)) {
      const callee = node.expression;
      const name = ts.isIdentifier(callee)
        ? callee.text
        : ts.isPropertyAccessExpression(callee)
          ? callee.name.text
          : "";
      const arg = node.arguments[0];
      const url = arg && (name === "href" || name === "navigate") ? literal(arg) : undefined;
      const old = url !== undefined ? oldRoute(url) : undefined;
      if (old !== undefined) report(file, at(node), RULES.frenchRoute, `${name}("${url}") : ${old}`);
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
}

// ---------- i18n ----------

const catalogs = files.filter(
  (f) =>
    (dirname(f) === join(SRC, "i18n") && /^(fr|en|daemon)\.ts$/.test(basename(f))) ||
    /\/pages\/[^/]+\/(strings|\w+Strings)\.ts$/.test(f),
);
type Side = { file: string; line: number; keys: Map<string, number> };
const groups = new Map<string, { fr?: Side; en?: Side }>();
for (const file of catalogs) {
  const text = readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const at = (node: ts.Node) => sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1;
  const base = /^(fr|en)\.ts$/.test(basename(file)) ? join(dirname(file), "core") : file;
  for (const stmt of sf.statements) {
    if (!ts.isVariableStatement(stmt)) continue;
    for (const decl of stmt.declarationList.declarations) {
      const lang = /^(\w*)(fr|en)$/.exec(decl.name.getText(sf));
      let init = decl.initializer;
      while (init && (ts.isAsExpression(init) || ts.isSatisfiesExpression(init))) init = init.expression;
      if (!lang || !init || !ts.isObjectLiteralExpression(init)) continue;
      const keys = new Map<string, number>();
      for (const p of init.properties) {
        const key = ts.isSpreadAssignment(p)
          ? `...${p.expression.getText(sf).replace(/(fr|en)$/, "*")}`
          : p.name?.getText(sf).replace(/^["']|["']$/g, "");
        if (key) keys.set(key, at(p));
      }
      const group = groups.get(`${base}#${lang[1]}`) ?? {};
      group[lang[2] as "fr" | "en"] = { file, line: at(decl), keys };
      groups.set(`${base}#${lang[1]}`, group);
    }
  }
}
for (const { fr, en } of groups.values()) {
  if (!fr || !en) continue;
  for (const [a, b, lang] of [
    [fr, en, "en"],
    [en, fr, "fr"],
  ] as const)
    for (const [key, line] of a.keys)
      if (!b.keys.has(key))
        report(
          a.file,
          line,
          RULES.i18nKeys,
          `« ${key} » absente en ${lang} (${relative(ROOT, b.file)}:${b.line})`,
        );
}

// ---------- Clés construites par gabarit ----------
//
// `t(`lvl.${level}`)` : le compilateur dit quelles valeurs le `${…}` peut prendre. Quand il les connaît (une union
// de littéraux, `undefined` compris), chaque clé produite doit exister ; sinon, au moins une clé doit répondre au
// gabarit. Une famille de clés supprimée, ou une valeur absente (« lvl.undefined »), échoue ici.

const allKeys = new Set<string>();
for (const file of files.filter((f) => /\/(fr|en|daemon|strings|\w+Strings)\.ts$/.test(f))) {
  const sf = ts.createSourceFile(
    file,
    readFileSync(file, "utf8"),
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TS,
  );
  const visit = (node: ts.Node): void => {
    if (ts.isPropertyAssignment(node) && (ts.isStringLiteral(node.name) || ts.isIdentifier(node.name)))
      allKeys.add(node.name.text);
    ts.forEachChild(node, visit);
  };
  visit(sf);
}

const config = ts.parseJsonConfigFileContent(
  ts.readConfigFile(join(ROOT, "tsconfig.json"), ts.sys.readFile).config,
  ts.sys,
  ROOT,
);
const program = ts.createProgram(tsFiles, { ...config.options, noEmit: true });
const checker = program.getTypeChecker();
const MAX_KEYS = 200;

/** The strings an expression can take, when the compiler knows them all. */
function values(expr: ts.Expression): string[] | undefined {
  const type = checker.getTypeAtLocation(expr);
  const out: string[] = [];
  for (const part of type.isUnion() ? type.types : [type]) {
    if (part.isStringLiteral() || part.isNumberLiteral()) out.push(String(part.value));
    else if (part.flags & ts.TypeFlags.Undefined) out.push("undefined");
    else if (part.flags & ts.TypeFlags.Null) out.push("null");
    else if (part.flags & ts.TypeFlags.BooleanLiteral) out.push(checker.typeToString(part));
    else return undefined;
  }
  return out;
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
for (const file of tsFiles) {
  const sf = program.getSourceFile(file);
  if (!sf) continue;
  const at = (node: ts.Node) => sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1;
  const visit = (node: ts.Node): void => {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === "t") {
      let arg = node.arguments[0];
      while (arg && (ts.isAsExpression(arg) || ts.isParenthesizedExpression(arg))) arg = arg.expression;
      if (arg && ts.isTemplateExpression(arg)) {
        const spans = arg.templateSpans.map((s) => ({ known: values(s.expression), tail: s.literal.text }));
        const count = spans.reduce((n, s) => n * (s.known?.length ?? 1), 1);
        if (spans.every((s) => s.known) && count <= MAX_KEYS) {
          let keys = [arg.head.text];
          for (const s of spans) keys = keys.flatMap((k) => (s.known ?? []).map((v) => k + v + s.tail));
          for (const key of keys.filter((k) => !allKeys.has(k)))
            report(file, at(node), RULES.templateKeys, `« ${key} » produite par ${arg.getText(sf)}`);
        } else {
          const pattern = new RegExp(
            `^${escape(arg.head.text)}${spans
              .map((s) => `${s.known ? `(${s.known.map(escape).join("|")})` : ".+"}${escape(s.tail)}`)
              .join("")}$`,
          );
          if (![...allKeys].some((k) => pattern.test(k)))
            report(file, at(node), RULES.templateKeys, `aucune clé pour ${arg.getText(sf)}`);
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
}

// ---------- Base figée ----------

type Baseline = Record<string, Record<string, number>>;
let baseline: Baseline = JSON.parse(readFileSync(BASELINE, "utf8"));
const counts: Baseline = {};
for (const h of hits) {
  const rule = (counts[h.rule.id] ??= {});
  rule[h.file] = (rule[h.file] ?? 0) + 1;
}

if (process.argv.includes("--shrink")) {
  const next: Baseline = {};
  for (const [rule, byFile] of Object.entries(baseline))
    for (const [file, frozen] of Object.entries(byFile)) {
      const n = Math.min(frozen, counts[rule]?.[file] ?? 0);
      if (n > 0) (next[rule] ??= {})[file] = n;
    }
  writeFileSync(BASELINE, `${JSON.stringify(next, null, 2)}\n`);
  baseline = next;
  console.log("Base de design resserrée.");
}

const all = process.argv.includes("--all");
let failed = 0;
const fixes = new Map<string, string>(Object.values(RULES).map((r) => [r.id, r.fix]));
for (const [rule, byFile] of Object.entries(counts)) {
  for (const [file, n] of Object.entries(byFile)) {
    const frozen = baseline[rule]?.[file] ?? 0;
    if (n <= frozen && !all) continue;
    if (n > frozen) failed++;
    for (const h of hits.filter((x) => x.rule.id === rule && x.file === file))
      console.error(`${h.file}:${h.line}  ${rule}  ${h.detail}  → ${fixes.get(rule)}`);
    if (n > frozen) console.error(`  ${file} : ${n} écart(s) « ${rule} », ${frozen} toléré(s)\n`);
  }
}
for (const [rule, byFile] of Object.entries(baseline))
  for (const [file, frozen] of Object.entries(byFile)) {
    const n = counts[rule]?.[file] ?? 0;
    if (n < frozen) {
      failed++;
      console.error(
        `${file} : ${n} écart(s) « ${rule} » au lieu de ${frozen} : lance node scripts/design-lint.ts --shrink`,
      );
    }
  }

const frozenTotal = Object.values(baseline).reduce(
  (s, r) => s + Object.values(r).reduce((a, b) => a + b, 0),
  0,
);
console.log(`Design : ${hits.length} écart(s), ${frozenTotal} figé(s) dans la base`);
if (failed > 0) process.exit(1);

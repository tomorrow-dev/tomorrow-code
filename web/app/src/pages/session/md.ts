import { Lexer, lexer, type Token, type Tokens } from "marked";
import { t } from "../../i18n";

/** A relative or absolute path, with an extension, and an optional `:line`. */
const PATH = /^((?:\.{0,2}\/)?(?:[\w.@-]+\/)*[\w.@-]+\.[A-Za-z0-9]{1,8})(?::\d+(?::\d+)?)?$/;

/** The file a `code` span names, without its line; null when it is not a path. */
export const pathOf = (s: string): string | null => PATH.exec(s)?.[1] ?? null;

export type Inline =
  | { t: "text"; v: string }
  | { t: "strong" | "em" | "del"; c: Inline[] }
  | { t: "code"; v: string; path: string | null }
  | { t: "link"; href: string; path: string | null; c: Inline[] }
  | { t: "br" };

export type Item = { task: boolean; checked: boolean; c: Node[] };

export type Node =
  | { t: "p"; c: Inline[] }
  | { t: "h"; level: number; c: Inline[] }
  | { t: "list"; ordered: boolean; start: number; items: Item[] }
  | { t: "code"; lang: string; v: string }
  | { t: "quote"; c: Node[] }
  | { t: "hr" }
  | { t: "table"; align: ("left" | "right" | "center" | null)[]; head: Inline[][]; rows: Inline[][][] };

const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" };
const decode = (s: string) => s.replace(/&(amp|lt|gt|quot|#39);/g, (_, e: string) => ENTITIES[e] ?? "");

/** Only web and mail links leave the page; anything else is shown as text. */
const SAFE_HREF = /^(https?:|mailto:)/i;

function inline(tokens: Token[] | undefined): Inline[] {
  const out: Inline[] = [];
  for (const tok of tokens ?? []) {
    switch (tok.type) {
      case "strong":
      case "em":
      case "del":
        out.push({ t: tok.type, c: inline(tok.tokens) });
        break;
      case "codespan": {
        const v = decode(tok.text);
        out.push({ t: "code", v, path: pathOf(v) });
        break;
      }
      case "link": {
        const href = (tok as Tokens.Link).href;
        const path = pathOf(href);
        if (path || SAFE_HREF.test(href)) out.push({ t: "link", href, path, c: inline(tok.tokens) });
        else out.push(...inline(tok.tokens));
        break;
      }
      case "image":
        out.push({ t: "text", v: (tok as Tokens.Image).text });
        break;
      case "br":
        out.push({ t: "br" });
        break;
      case "text":
        if ("tokens" in tok && tok.tokens?.length) out.push(...inline(tok.tokens));
        else out.push({ t: "text", v: decode(tok.text) });
        break;
      default:
        // Raw HTML of the agent and escapes stay plain text: nothing reaches the DOM as markup.
        out.push({ t: "text", v: tok.type === "escape" ? tok.text : decode(tok.raw) });
    }
  }
  return out;
}

function block(tokens: Token[]): Node[] {
  const out: Node[] = [];
  for (const tok of tokens) {
    switch (tok.type) {
      case "space":
      case "def":
        break;
      case "heading":
        out.push({ t: "h", level: tok.depth, c: inline(tok.tokens) });
        break;
      case "paragraph":
        out.push({ t: "p", c: inline(tok.tokens) });
        break;
      case "text":
        out.push({
          t: "p",
          c: tok.tokens?.length ? inline(tok.tokens) : [{ t: "text", v: decode(tok.text) }],
        });
        break;
      case "code":
        out.push({ t: "code", lang: (tok.lang ?? "").split(/\s/)[0] ?? "", v: tok.text });
        break;
      case "blockquote":
        out.push({ t: "quote", c: block(tok.tokens ?? []) });
        break;
      case "hr":
        out.push({ t: "hr" });
        break;
      case "list": {
        const l = tok as Tokens.List;
        out.push({
          t: "list",
          ordered: l.ordered,
          start: typeof l.start === "number" ? l.start : 1,
          items: l.items.map((it) => ({
            task: it.task,
            checked: !!it.checked,
            c: block(it.tokens.filter((x) => x.type !== "checkbox")),
          })),
        });
        break;
      }
      case "table": {
        const tb = tok as Tokens.Table;
        out.push({
          t: "table",
          align: tb.align,
          head: tb.header.map((c) => inline(c.tokens)),
          rows: tb.rows.map((r) => r.map((c) => inline(c.tokens))),
        });
        break;
      }
      default:
        out.push({ t: "p", c: [{ t: "text", v: tok.raw.trim() }] });
    }
  }
  return out;
}

/** One line of Markdown (bold, italic, code, links) as plain data. */
export function parseInline(source: string): Inline[] {
  return inline(Lexer.lexInline(source, { gfm: true }));
}

const textOf = (c: Inline[]): string =>
  c.map((x) => (x.t === "text" || x.t === "code" ? x.v : x.t === "br" ? " " : textOf(x.c))).join("");

/** One line of Markdown without its marks, for an `aria-label` or a `title`. */
export const plainText = (source: string): string => textOf(parseInline(source));

/** The files tmrw hands an agent to write its report in (`…/mission-report-2034.txt`): internal, « le dossier de tmrw ». */
const SIDE_FILE = /`?(?:[^\s`]*\/)?(?:mission-report|report)-\d+\.txt`?/g;
/** A file in the data of tmrw (`/home/x/.local/share/tmrw/projects/…/MEMORY.md`): its name is enough. */
const DATA_PATH = /(?:~|\/[^\s`]*?)\/\.local\/share\/tmrw\/(?:[^\s`]*\/)?([^\s/`]+)/g;
/** An item named by its id or its file (`ol55`, `ol55-direction-artistique`), bare or as code, never inside a path. */
const ITEM_ID = /(?<![\w./#:-])(`?)([a-z0-9]{4})((?:-[a-z0-9]+)*)\1(?![\w/]|\.\w)/g;

/**
 * `text` as the person reads it: the absolute paths under one of `roots` made relative to it
 * (`/home/x/p/src/a.ts` → `src/a.ts`), the report files of tmrw said in words, the files of its data by their name,
 * and an item named by its id alone by its title in `titles`. Code blocks keep their paths made relative, nothing else.
 */
export function readable(text: string, roots: string[], titles: ReadonlyMap<string, string>): string {
  let out = text;
  for (const root of roots) {
    if (!root || root === "/") continue;
    const base = root.endsWith("/") ? root : `${root}/`;
    out = out.split(base).join("");
  }
  return out
    .split(/(```[\s\S]*?```)/)
    .map((part, i) =>
      i % 2
        ? part
        : part
            .replace(SIDE_FILE, t("text.tmrw_folder"))
            .replace(DATA_PATH, "$1")
            .replace(ITEM_ID, (all, _tick, id: string) => {
              const title = titles.get(id);
              return title ? `« ${title} »` : all;
            }),
    )
    .join("");
}

/** GitHub-flavoured Markdown as a tree of plain data: rendering it never goes through `innerHTML`. */
export function parse(source: string): Node[] {
  return block(lexer(source, { gfm: true }));
}

/**
 * A parser for a text that only grows (an answer that streams): the blocks before the last one are
 * settled, parsed once and kept, so that a new piece only parses the end. A text that does not
 * continue the previous one starts over.
 */
export function createParser(): (source: string) => Node[] {
  let settledRaw = 0;
  let settled: Node[] = [];
  let seen = "";
  return (source) => {
    if (!source.startsWith(seen)) {
      settledRaw = 0;
      settled = [];
    }
    seen = source;
    const tokens = lexer(source.slice(settledRaw), { gfm: true });
    let last = tokens.length - 1;
    while (last >= 0 && tokens[last]?.type === "space") last--;
    if (last > 0) {
      const done = tokens.slice(0, last);
      settledRaw += done.reduce((n, tok) => n + tok.raw.length, 0);
      settled = [...settled, ...block(done)];
    }
    return [...settled, ...block(tokens.slice(Math.max(last, 0)))];
  };
}

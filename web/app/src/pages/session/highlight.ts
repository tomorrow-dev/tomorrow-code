import { classHighlighter, highlightCode, tagHighlighter, tags } from "@lezer/highlight";
import { grammar, languageOf } from "../../core/languages";

/** The classes of lezer, plus the tags it leaves without one: tag and attribute names, function names. */
const HIGHLIGHTERS = [
  classHighlighter,
  tagHighlighter([
    { tag: tags.tagName, class: "tok-tagName" },
    { tag: tags.attributeName, class: "tok-attributeName" },
    { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], class: "tok-function" },
  ]),
];

/** The code as lines of spans `[text, classes]`, `tok-*` classes from lezer; null for an unknown language. */
export async function highlightLines(code: string, lang: string): Promise<[string, string][][] | null> {
  const known = languageOf(lang);
  if (!known) return null;
  const tree = (await grammar(known)).language.parser.parse(code);
  const out: [string, string][][] = [[]];
  highlightCode(
    code,
    tree,
    HIGHLIGHTERS,
    (text, cls) => out[out.length - 1]?.push([text, cls]),
    () => out.push([]),
  );
  return out;
}

/** The code as spans of `[text, classes]`, its line breaks as `["\n", ""]`; null for an unknown language. */
export async function highlight(code: string, lang: string): Promise<[string, string][] | null> {
  const lines = await highlightLines(code, lang);
  return lines && lines.flatMap((l, i) => (i ? [["\n", ""] as [string, string], ...l] : l));
}

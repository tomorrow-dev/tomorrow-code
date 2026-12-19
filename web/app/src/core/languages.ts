import type { LanguageSupport, StreamParser } from "@codemirror/language";

/**
 * A language the page colors: its name, the names a fenced block or a path gives it, and its grammar. A grammar is
 * its own chunk, loaded the first time a file or a block of that language shows; the editor takes it as is, the
 * static coloring of the feed takes its parser.
 */
export interface Lang {
  name: string;
  label: string;
  aliases: string[];
  extensions: string[];
  /** Whole file names (`Dockerfile`), compared without case. */
  files: string[];
  load: () => Promise<LanguageSupport>;
}

/** A grammar of `@codemirror/legacy-modes`, wrapped as a language. */
const stream = async (parser: Promise<StreamParser<unknown>>): Promise<LanguageSupport> => {
  const [{ LanguageSupport, StreamLanguage }, p] = await Promise.all([
    import("@codemirror/language"),
    parser,
  ]);
  return new LanguageSupport(StreamLanguage.define(p));
};

const words = (s: string) => Object.fromEntries(s.split(" ").map((w) => [w, true]));

const wgsl = async () => {
  const { clike } = await import("@codemirror/legacy-modes/mode/clike");
  return clike({
    name: "wgsl",
    keywords: words(
      "alias break case const const_assert continue continuing default diagnostic discard else enable fn for if " +
        "let loop override requires return struct switch var while function private storage uniform workgroup " +
        "read write read_write",
    ),
    types: words(
      "bool f16 f32 i32 u32 vec2 vec3 vec4 vec2f vec3f vec4f vec2i vec3i vec4i vec2u vec3u vec4u vec2h vec3h vec4h " +
        "mat2x2 mat2x3 mat2x4 mat3x2 mat3x3 mat3x4 mat4x2 mat4x3 mat4x4 mat2x2f mat3x3f mat4x4f array atomic ptr " +
        "sampler sampler_comparison texture_1d texture_2d texture_2d_array texture_3d texture_cube " +
        "texture_cube_array texture_multisampled_2d texture_storage_1d texture_storage_2d texture_storage_2d_array " +
        "texture_storage_3d texture_depth_2d texture_depth_2d_array texture_depth_cube texture_depth_cube_array",
    ),
    blockKeywords: words("continuing else for if loop switch while"),
    atoms: words("true false"),
    builtin: words(
      "abs acos all any asin atan atan2 ceil clamp cos cross degrees distance dot exp exp2 floor fract length " +
        "log log2 max min mix normalize pow radians reflect round select sign sin smoothstep sqrt step tan " +
        "textureLoad textureSample textureSampleLevel textureStore transpose trunc",
    ),
    hooks: { "@": (s: { eatWhile(r: RegExp): boolean }) => (s.eatWhile(/[\w]/), "meta") },
  });
};

const L = (
  name: string,
  label: string,
  load: () => Promise<LanguageSupport>,
  more: { aliases?: string[]; extensions?: string[]; files?: string[] } = {},
): Lang => ({ name, label, load, aliases: [], extensions: [], files: [], ...more });

const LANGS: Lang[] = [
  L("rust", "Rust", async () => (await import("@codemirror/lang-rust")).rust(), {
    aliases: ["rs"],
    extensions: ["rs"],
  }),
  L("json", "JSON", async () => (await import("@codemirror/lang-json")).json(), {
    aliases: ["jsonc", "json5"],
    extensions: ["json", "jsonc", "json5"],
  }),
  L("javascript", "JavaScript", async () => (await import("@codemirror/lang-javascript")).javascript(), {
    aliases: ["js", "node", "mjs", "cjs"],
    extensions: ["js", "mjs", "cjs"],
  }),
  L("jsx", "JSX", async () => (await import("@codemirror/lang-javascript")).javascript({ jsx: true }), {
    extensions: ["jsx"],
  }),
  L(
    "typescript",
    "TypeScript",
    async () => (await import("@codemirror/lang-javascript")).javascript({ typescript: true }),
    { aliases: ["ts", "mts", "cts"], extensions: ["ts", "mts", "cts"] },
  ),
  L(
    "tsx",
    "TSX",
    async () => (await import("@codemirror/lang-javascript")).javascript({ typescript: true, jsx: true }),
    { extensions: ["tsx"] },
  ),
  L("markdown", "Markdown", async () => (await import("@codemirror/lang-markdown")).markdown(), {
    aliases: ["md"],
    extensions: ["md", "markdown", "mdx"],
  }),
  L("python", "Python", async () => (await import("@codemirror/lang-python")).python(), {
    aliases: ["py", "python3"],
    extensions: ["py", "pyi"],
  }),
  L("shell", "Shell", () => stream(import("@codemirror/legacy-modes/mode/shell").then((m) => m.shell)), {
    aliases: ["bash", "sh", "zsh", "shellscript", "make", "makefile"],
    extensions: ["sh", "bash", "zsh", "mk"],
    files: [".bashrc", ".zshrc", ".profile", ".bash_profile", ".envrc", "makefile", "gnumakefile"],
  }),
  L("toml", "TOML", () => stream(import("@codemirror/legacy-modes/mode/toml").then((m) => m.toml)), {
    extensions: ["toml"],
    files: ["cargo.lock"],
  }),
  L("yaml", "YAML", async () => (await import("@codemirror/lang-yaml")).yaml(), {
    aliases: ["yml"],
    extensions: ["yaml", "yml"],
  }),
  L("css", "CSS", async () => (await import("@codemirror/lang-css")).css(), { extensions: ["css"] }),
  L("scss", "SCSS", async () => (await import("@codemirror/lang-sass")).sass(), { extensions: ["scss"] }),
  L("html", "HTML", async () => (await import("@codemirror/lang-html")).html(), {
    aliases: ["htm"],
    extensions: ["html", "htm"],
  }),
  L("xml", "XML", async () => (await import("@codemirror/lang-xml")).xml(), {
    aliases: ["svg"],
    extensions: ["xml", "svg", "xsd", "xsl", "plist"],
  }),
  L("sql", "SQL", async () => (await import("@codemirror/lang-sql")).sql(), { extensions: ["sql"] }),
  L("c", "C", async () => (await import("@codemirror/lang-cpp")).cpp(), {
    aliases: ["h"],
    extensions: ["c", "h"],
  }),
  L("cpp", "C++", async () => (await import("@codemirror/lang-cpp")).cpp(), {
    aliases: ["c++", "cxx", "cc", "hpp"],
    extensions: ["cpp", "cc", "cxx", "hpp", "hh", "hxx"],
  }),
  L("go", "Go", async () => (await import("@codemirror/lang-go")).go(), {
    aliases: ["golang"],
    extensions: ["go"],
  }),
  L("java", "Java", async () => (await import("@codemirror/lang-java")).java(), { extensions: ["java"] }),
  L("wgsl", "WGSL", () => stream(wgsl()), { extensions: ["wgsl"] }),
  L("glsl", "GLSL", () => stream(import("@codemirror/legacy-modes/mode/clike").then((m) => m.shader)), {
    aliases: ["shader"],
    extensions: ["glsl", "vert", "frag", "comp", "geom", "tesc", "tese"],
  }),
  L(
    "dockerfile",
    "Dockerfile",
    () => stream(import("@codemirror/legacy-modes/mode/dockerfile").then((m) => m.dockerFile)),
    {
      aliases: ["docker", "containerfile"],
      extensions: ["dockerfile"],
      files: ["dockerfile", "containerfile"],
    },
  ),
  L("diff", "Diff", () => stream(import("@codemirror/legacy-modes/mode/diff").then((m) => m.diff)), {
    aliases: ["patch"],
    extensions: ["diff", "patch"],
  }),
];

const BY_NAME = new Map<string, Lang>();
const BY_EXT = new Map<string, Lang>();
const BY_FILE = new Map<string, Lang>();
for (const l of LANGS) {
  for (const n of [l.name, ...l.aliases, ...l.extensions]) if (!BY_NAME.has(n)) BY_NAME.set(n, l);
  for (const e of l.extensions) BY_EXT.set(e, l);
  for (const f of l.files) BY_FILE.set(f, l);
}

/** The language a fenced block names (`ts`, `bash`, `py`): a name, an alias or an extension. */
export const languageOf = (name: string): Lang | undefined => BY_NAME.get(name.trim().toLowerCase());

/** The language of a file, from its name (`Dockerfile`, `Makefile`) or its extension. */
export function languageOfPath(path: string): Lang | undefined {
  const base = (path.split(/[\\/]/).pop() ?? "").toLowerCase();
  const byFile = BY_FILE.get(base);
  if (byFile) return byFile;
  if (base.startsWith("dockerfile.")) return BY_FILE.get("dockerfile");
  const dot = base.lastIndexOf(".");
  return dot > 0 ? BY_EXT.get(base.slice(dot + 1)) : undefined;
}

const loaded = new Map<string, Promise<LanguageSupport>>();

/** The grammar of a language, loaded once. */
export function grammar(lang: Lang): Promise<LanguageSupport> {
  let p = loaded.get(lang.name);
  if (!p) loaded.set(lang.name, (p = lang.load()));
  return p;
}

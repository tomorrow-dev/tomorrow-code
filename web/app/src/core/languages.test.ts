import { describe, expect, it } from "vitest";
import { highlight, highlightLines } from "../pages/session/highlight";
import { languageOf, languageOfPath } from "./languages";

describe("languages", () => {
  it("finds a language by its name, an alias or an extension", () => {
    expect(languageOf("bash")?.name).toBe("shell");
    expect(languageOf("ZSH")?.name).toBe("shell");
    expect(languageOf("py")?.name).toBe("python");
    expect(languageOf("jsonc")?.name).toBe("json");
    expect(languageOf("svg")?.name).toBe("xml");
    expect(languageOf("tsx")?.name).toBe("tsx");
    expect(languageOf("brainfuck")).toBeUndefined();
  });

  it("finds the language of a file by its name, then its extension", () => {
    expect(languageOfPath("crates/tmrw/src/main.rs")?.name).toBe("rust");
    expect(languageOfPath("web/app/src/App.tsx")?.name).toBe("tsx");
    expect(languageOfPath("infra/Dockerfile")?.name).toBe("dockerfile");
    expect(languageOfPath("Dockerfile.dev")?.name).toBe("dockerfile");
    expect(languageOfPath("Makefile")?.name).toBe("shell");
    expect(languageOfPath("Cargo.lock")?.name).toBe("toml");
    expect(languageOfPath("shaders/sky.wgsl")?.name).toBe("wgsl");
    expect(languageOfPath("shaders/sky.frag")?.name).toBe("glsl");
    expect(languageOfPath(".github/ci.yml")?.name).toBe("yaml");
    expect(languageOfPath("README")).toBeUndefined();
    expect(languageOfPath(".gitignore")).toBeUndefined();
  });
});

const classesOf = (spans: [string, string][] | null, text: string) =>
  spans?.filter(([t]) => t === text).map(([, c]) => c);

describe("highlight", () => {
  it("colors python", async () => {
    const spans = await highlight('def f(x):\n    return "a"  # done', "python");
    expect(classesOf(spans, "def")).toContain("tok-keyword");
    expect(classesOf(spans, '"a"')).toContain("tok-string");
    expect(classesOf(spans, "# done")).toContain("tok-comment");
  });

  it("colors a legacy grammar: shell", async () => {
    const spans = await highlight('if true; then echo "hi"; fi # end', "bash");
    expect(classesOf(spans, "if")).toContain("tok-keyword");
    expect(spans?.some(([t, c]) => t.includes("hi") && c.includes("tok-string"))).toBe(true);
    expect(classesOf(spans, "# end")).toContain("tok-comment");
  });

  it("colors yaml, line by line", async () => {
    const lines = await highlightLines("name: tmrw\n# a comment\ncount: 3", "yml");
    expect(lines).toHaveLength(3);
    expect(lines?.[1]?.map(([, c]) => c)).toContain("tok-comment");
    expect(lines?.[2]?.find(([t]) => t === "3")?.[1]).toContain("tok-number");
  });

  it("leaves an unknown language plain", async () => {
    expect(await highlight("x", "brainfuck")).toBeNull();
  });
});

import type { Ask } from "../src/gen/Ask.ts";
import type { Block } from "../src/gen/Block.ts";
import type { DetailChange } from "../src/gen/DetailChange.ts";
import type { DetailDelta } from "../src/gen/DetailDelta.ts";
import type { Mate } from "../src/gen/Mate.ts";
import type { Permission } from "../src/gen/Permission.ts";
import type { Session } from "../src/gen/Session.ts";
import type { SessionDetail } from "../src/gen/SessionDetail.ts";
import type { Step } from "../src/gen/Step.ts";
import type { Todo } from "../src/gen/Todo.ts";
import type { Turn } from "../src/gen/Turn.ts";

const now = () => Math.floor(Date.now() / 1000);

const mates = (state: "waiting" | "working" | "done", wire: string): Mate[] => [
  {
    id: "main",
    name: "agent",
    what: "",
    state: "working",
    time: null,
    role: "opus-5.5 · high",
    parent: null,
  },
  {
    id: "explore",
    name: "explore",
    what: state === "waiting" ? "va chercher les autres décodeurs SSE" : wire,
    state: state === "waiting" ? "queued" : state,
    time: null,
    role: "haiku-5.5 · lecture seule",
    parent: "main",
  },
  {
    id: "tests",
    name: "tests",
    what: state === "waiting" ? "attend le correctif pour lancer la suite" : "suite complète",
    state: state === "waiting" ? "queued" : state,
    time: null,
    role: "sonnet-5.5 · cargo test",
    parent: "main",
  },
  {
    id: "revue",
    name: "revue",
    what: state === "waiting" ? "confrontera le diff à l'ADR 0017" : "ADR 0017 : aucun écart",
    state: state === "waiting" ? "queued" : state,
    time: null,
    role: "sonnet-5.5 · ADR 0017",
    parent: "main",
  },
  {
    id: "lint",
    name: "clippy",
    what: "",
    state: state === "done" ? "done" : "queued",
    time: null,
    role: "outil, lancé par la revue",
    parent: "revue",
  },
];

const todos = (stage: number): Todo[] => [
  { text: "Trouver où les blocs sont perdus", state: "done", proofs: [] },
  { text: "Garder le reste du tampon", state: "done", proofs: [{ kind: "commit", sha: "4f67f8b2" }] },
  {
    text: "Test des blocs coupés",
    state: "done",
    proofs: [
      {
        kind: "check",
        command: "cargo test -p tmrw-provider",
        exit_code: 0,
        excerpt: "test result: ok. 41 passed",
      },
    ],
  },
  { text: "Cas UTF-8 coupé", state: stage === 0 ? "working" : "done", proofs: [] },
  {
    text: "clippy sur le workspace",
    state: stage === 0 ? "queued" : stage === 1 ? "working" : "done",
    proofs: [],
  },
];

const wireDiff: Step = {
  id: "s5",
  kind: "edit",
  title: "Edit `gemini/wire.rs`",
  summary: null,
  added: 8,
  removed: 3,
  status: "done",
  body: [
    {
      part: "diff",
      hunk: "@@ -131,9 +131,14 @@ impl SseDecoder",
      lines: [
        { kind: "context", text: "     let end = match self.buf.iter().rposition(|b| *b == b'\\n') {" },
        { kind: "removed", text: "-        Some(i) => i," },
        { kind: "added", text: "+        Some(i) => i + 1," },
        { kind: "added", text: "+        // Pas de fin de ligne : le bloc continue au chunk suivant." },
        { kind: "context", text: "         None => return Vec::new()," },
        { kind: "context", text: "     };" },
        { kind: "removed", text: "-    self.buf.clear();" },
        { kind: "removed", text: "-    let ready = self.buf.clone();" },
        { kind: "added", text: "+    let rest = self.buf.split_off(end);" },
        { kind: "added", text: "+    let ready = std::mem::replace(&mut self.buf, rest);" },
      ],
    },
  ],
};

const turn1 = (t0: number): Turn => ({
  id: "t1",
  user: {
    text: "Les blocs `thought` de Gemini disparaissent quand le stream coupe au milieu. Corrige et ajoute un test.",
    at: t0 - 780,
    attachments: [],
  },
  blocks: [
    { block: "intent", text: "Trouve où le décodeur perd les blocs coupés." },
    {
      block: "step",
      step: {
        id: "s1",
        kind: "reasoning",
        title: "Raisonnement",
        summary: "14 s",
        added: null,
        removed: null,
        status: "done",
        body: [
          {
            part: "text",
            text: "Le symptôme n'apparaît qu'avec des chunks longs : le tampon est probablement vidé avant que le bloc soit complet. Je commence par les appels à `decode`.",
          },
          { part: "raw", text: "thinking_tokens: 1 204 · signature: 9f3c…e1" },
        ],
      },
    },
    {
      block: "step",
      step: {
        id: "s2",
        kind: "grep",
        title: 'Grep `"thought"` dans `crates/tmrw-provider`',
        summary: "9 résultats",
        added: null,
        removed: null,
        status: "done",
        body: [{ part: "text", text: "3 dans `gemini/wire.rs`, 4 dans `gemini/mod.rs`, 2 dans les tests." }],
      },
    },
    {
      block: "step",
      step: {
        id: "s3",
        kind: "read",
        title: "Read `gemini/wire.rs`",
        summary: "212 lignes",
        added: null,
        removed: null,
        status: "done",
        body: [
          { part: "text", text: "Le décodeur SSE de Gemini : un tampon, une boucle sur les lignes `data:`." },
          { part: "open_file", path: "crates/tmrw-provider/src/gemini/wire.rs" },
        ],
      },
    },
    {
      block: "text",
      text: "Le décodeur vide son tampon à chaque événement : un bloc `thought` coupé sur deux chunks est perdu. Je garde le reste du tampon jusqu'au chunk suivant.",
    },
    { block: "step", step: wireDiff },
    {
      block: "step",
      step: {
        id: "s6",
        kind: "edit",
        title: "Edit `tests/gemini.rs` · test `thought_split_across_chunks`",
        summary: null,
        added: 34,
        removed: null,
        status: "done",
        body: [
          {
            part: "text",
            text: "Coupe un bloc `thought` à chaque octet possible et vérifie que le texte reconstitué est identique.",
          },
        ],
      },
    },
    {
      block: "step",
      step: {
        id: "s7",
        kind: "bash",
        title: "Bash `cargo test -p tmrw-provider`",
        summary: "41 verts · 38 s",
        added: null,
        removed: null,
        status: "done",
        body: [
          {
            part: "terminal",
            lines: [
              { kind: "plain", text: "running 41 tests" },
              { kind: "ok", text: "test gemini::thought_split_across_chunks ... ok" },
              { kind: "ok", text: "test gemini::stream_text_only ... ok" },
              ...Array.from({ length: 16 }, (_, i) => ({
                kind: "ok" as const,
                text: `test gemini::case_${i} ... ok`,
              })),
              { kind: "ok", text: "test result: ok. 41 passed; 0 failed" },
            ],
          },
        ],
      },
    },
    {
      block: "text",
      text: "## Bilan\n\nLe décodeur garde le reste du tampon (`gemini/wire.rs:88`) :\n\n| Élément | Valeur | Note |\n|---|---:|---|\n| Tests | **41** | tous verts |\n| Couverture | **93 %** | ~~88 %~~ avant |\n\n- un bloc `thought` coupé est recollé ;\n- le test `thought_split_across_chunks` le couvre.\n\n```rust\nfn keep_tail(buf: &mut String) -> usize {\n    // garde la fin incomplète\n    buf.len()\n}\n```",
    },
  ],
  recap: {
    files: 2,
    tests: "41 tests verts",
    secs: 192,
    cost: "1 % de 5 h",
    proofs: [
      {
        kind: "check",
        command: "cargo test -p tmrw-provider",
        exit_code: 0,
        excerpt: "test result: ok. 41 passed",
      },
    ],
  },
});

const turn2 = (t0: number): Turn => ({
  id: "t2",
  user: {
    text: "Vérifie aussi le cas où le chunk coupe au milieu d'un caractère UTF-8, puis lance clippy.",
    at: t0 - 60,
    attachments: [],
  },
  blocks: [],
  recap: null,
});

/** The asks of a long day: one subject per turn, each read through a different kind of step. */
const LONG: [string, Step["kind"], string, string][] = [
  [
    "Fais le tour du décodeur SSE de Gemini et dis-moi ce qui te paraît fragile.",
    "read",
    "Read `gemini/wire.rs`",
    "212 lignes",
  ],
  [
    "Où est-ce qu'on coupe les trames `data:` ?",
    "grep",
    'Grep `"data:"` dans `crates/tmrw-provider`',
    "6 résultats",
  ],
  [
    "Lance les tests du provider pour avoir une base.",
    "bash",
    "Bash `cargo test -p tmrw-provider`",
    "41 verts · 38 s",
  ],
  ["Pourquoi le test `stream_text_only` est-il si lent ?", "reasoning", "Raisonnement", "9 s"],
  [
    "Regarde comment Claude Code gère la même coupure.",
    "other",
    "WebFetch `docs.anthropic.com/streaming`",
    "18 Ko",
  ],
  ["Liste les appels à `decode` dans tout le dépôt.", "grep", "Grep `decode(` dans le dépôt", "14 résultats"],
  ["Lis `gemini/mod.rs` en entier.", "read", "Read `gemini/mod.rs`", "388 lignes"],
  [
    "Mesure le temps du décodage sur un gros flux.",
    "bash",
    "Bash `cargo bench -p tmrw-provider sse`",
    "1,8 ms par Mo",
  ],
  ["Est-ce que le tampon peut grossir sans limite ?", "reasoning", "Raisonnement", "21 s"],
  [
    "Cherche les autres décodeurs qui vident leur tampon.",
    "grep",
    "Grep `buf.clear()` dans `crates`",
    "3 résultats",
  ],
  ["Lis le décodeur d'OpenAI pour comparer.", "read", "Read `openai/stream.rs`", "174 lignes"],
  ["Vérifie la version de `bytes` qu'on utilise.", "bash", "Bash `cargo tree -i bytes`", "bytes v1.9.0"],
  ["Résume ce qu'on sait jusqu'ici.", "reasoning", "Raisonnement", "6 s"],
  ["Ouvre l'issue #412 et dis-moi si c'est le même bug.", "other", "GitHub `issue view 412`", "ouverte"],
  ["Lis les tests existants de Gemini.", "read", "Read `tests/gemini.rs`", "301 lignes"],
  ["Lance clippy sur le provider.", "bash", "Bash `cargo clippy -p tmrw-provider`", "aucun avertissement"],
  [
    "Cherche où on journalise les blocs perdus.",
    "grep",
    'Grep `"dropped"` dans `crates/tmrw-provider`',
    "2 résultats",
  ],
  ["Pourquoi le flux d'Anthropic ne perd rien ?", "reasoning", "Raisonnement", "17 s"],
  ["Lis `anthropic/sse.rs`.", "read", "Read `anthropic/sse.rs`", "256 lignes"],
  ["Corrige le décodeur pour qu'il garde la fin du tampon.", "edit", "Edit `gemini/wire.rs`", ""],
  ["Relance les tests.", "bash", "Bash `cargo test -p tmrw-provider`", "41 verts · 37 s"],
  [
    "Cherche un flux réel coupé dans les journaux.",
    "grep",
    'Grep `"thought"` dans `~/.tmrw/logs`',
    "1 résultat",
  ],
  ["Lis ce journal autour de la coupure.", "read", "Read `~/.tmrw/logs/2026-12-10.jsonl`", "40 lignes"],
  [
    "Rejoue ce flux contre le décodeur corrigé.",
    "bash",
    "Bash `tmrw replay ~/.tmrw/logs/2026-12-10.jsonl`",
    "aucun bloc perdu",
  ],
  ["Est-ce qu'il reste un cas où on perd du texte ?", "reasoning", "Raisonnement", "12 s"],
  [
    "Regarde la doc de Gemini sur les blocs `thought`.",
    "other",
    "WebFetch `ai.google.dev/gemini-api/docs/thinking`",
    "26 Ko",
  ],
  [
    "Cherche les tests qui coupent au milieu d'un caractère.",
    "grep",
    "Grep `utf8` dans `crates/tmrw-provider/tests`",
    "aucun résultat",
  ],
  ["Lis `keep_tail` et explique-le-moi.", "read", "Read `gemini/wire.rs:88`", "24 lignes"],
  ["Lance toute la suite du workspace.", "bash", "Bash `cargo test --workspace`", "1 204 verts · 3 min"],
  ["Prépare un résumé pour la PR.", "reasoning", "Raisonnement", "8 s"],
  ["Vérifie l'état de la branche avant de pousser.", "bash", "Bash `git status --short`", "2 fichiers"],
];

const longStep = (i: number, kind: Step["kind"], title: string, summary: string): Step => {
  if (kind === "edit") return { ...wireDiff, id: `l${i}` };
  const body: Step["body"] =
    kind === "bash"
      ? [
          {
            part: "terminal",
            lines: [
              { kind: "plain", text: `$ ${title.replace(/^Bash `|`$/g, "")}` },
              { kind: "ok", text: summary },
            ],
          },
        ]
      : kind === "reasoning"
        ? [
            {
              part: "text",
              text: "Je relis ce que les étapes précédentes ont montré avant d'aller plus loin.",
            },
          ]
        : [{ part: "text", text: `${summary} : rien d'inattendu, la suite tient.` }];
  return { id: `l${i}`, kind, title, summary, added: null, removed: null, status: "done", body };
};

/** A day of work in one session: 31 closed turns, then one that waits on a permission and a question. */
function longTurns(t0: number): Turn[] {
  const turns: Turn[] = LONG.map(([text, kind, title, summary], i) => ({
    id: `l${i}`,
    user: { text, at: t0 - (LONG.length - i) * 600, attachments: [] },
    blocks: [
      { block: "step", step: longStep(i, kind, title, summary) },
      {
        block: "text",
        text:
          kind === "edit"
            ? "Le décodeur garde maintenant la fin incomplète du tampon jusqu'au chunk suivant."
            : `C'est fait. ${summary ? `Résultat : ${summary}.` : ""}`,
      },
    ],
    recap: {
      files: kind === "edit" ? 1 : 0,
      tests: kind === "bash" ? summary : null,
      secs: 20 + ((i * 37) % 160),
      cost: "1 % de 5 h",
      proofs: [],
    },
  }));
  turns.push({
    id: "l-now",
    user: { text: "C'est bon pour moi : pousse la branche et ouvre la PR.", at: t0 - 40, attachments: [] },
    blocks: [
      { block: "intent", text: "Pousse la branche, puis ouvre la PR." },
      {
        block: "step",
        step: {
          id: "l-push",
          kind: "bash",
          title: "Bash `git push -u origin fix/sse-utf8`",
          summary: null,
          added: null,
          removed: null,
          status: "running",
          body: [],
        },
      },
    ],
    recap: null,
  });
  return turns;
}

const LONG_PERMISSION: Permission = {
  id: "perm-push",
  agent: null,
  tool: "Bash",
  kind: "call",
  summary: "git push -u origin fix/sse-utf8",
  reason: "Pousser vers le dépôt distant demande ton accord.",
  rule: "Bash(git push:*)",
  irreversible: false,
};

const LONG_ASK: Ask = {
  id: "ask-pr",
  agent: "revue",
  questions: [
    {
      question: "La PR part vers quelle branche ?",
      header: "Branche",
      multi_select: false,
      options: [
        { label: "main", description: "La branche par défaut du dépôt." },
        { label: "release/0.4", description: "La prochaine version, déjà gelée." },
      ],
    },
  ],
};

/** What `/diff` answers: three files changed by the session, the last turn only the first. */
export function diffPatch(scope: "session" | "last_turn"): string {
  const wire = `diff --git a/crates/tmrw-provider/src/gemini/wire.rs b/crates/tmrw-provider/src/gemini/wire.rs
--- a/crates/tmrw-provider/src/gemini/wire.rs
+++ b/crates/tmrw-provider/src/gemini/wire.rs
@@ -131,9 +131,14 @@ impl SseDecoder
     let end = match self.buf.iter().rposition(|b| *b == b'\\n') {
-        Some(i) => i,
+        Some(i) => i + 1,
+        // Pas de fin de ligne : le bloc continue au chunk suivant.
         None => return Vec::new(),
     };
-    self.buf.clear();
-    let ready = self.buf.clone();
+    let rest = self.buf.split_off(end);
+    let ready = std::mem::replace(&mut self.buf, rest);
@@ -210,4 +215,6 @@ impl SseDecoder
     fn reset(&mut self) {
         self.buf.clear();
+        self.dropped = 0;
+        self.seen = 0;
     }
`;
  if (scope === "last_turn") return wire;
  return `${wire}diff --git a/crates/tmrw-provider/tests/gemini.rs b/crates/tmrw-provider/tests/gemini.rs
--- a/crates/tmrw-provider/tests/gemini.rs
+++ b/crates/tmrw-provider/tests/gemini.rs
@@ -298,3 +298,21 @@ fn stream_text_only() {
     assert_eq!(text, "bonjour");
 }
+
+#[test]
+fn thought_split_across_chunks() {
+    let raw = fixture("thought.sse");
+    for cut in 1..raw.len() {
+        let (a, b) = raw.split_at(cut);
+        assert_eq!(decode_all(&[a, b]), decode_all(&[&raw]));
+    }
+}
+
+#[test]
+fn utf8_split_across_chunks() {
+    for text in ["é", "日"] {
+        let raw = sse_text(text);
+        for cut in 1..raw.len() {
+            let (a, b) = raw.split_at(cut);
+            assert_eq!(decode_all(&[a, b]), text);
+        }
+    }
+}
diff --git a/CHANGELOG.md b/CHANGELOG.md
--- a/CHANGELOG.md
+++ b/CHANGELOG.md
@@ -1,5 +1,6 @@
 # Changelog
 
 ## À venir
 
+- Gemini : un bloc \`thought\` coupé entre deux trames n'est plus perdu.
 - Router : choix du modèle par pas.
`;
}

export function detailFor(s: Session): SessionDetail {
  const t0 = now();
  const isMain = s.id === "sse";
  const isLong = s.id === "long";
  return {
    seq: 1,
    mission: [],
    tasks: s.running,
    commands: [],
    history: [],
    models: [
      { name: "claude-opus-5-5", efforts: ["low", "medium", "high", "xhigh", "max"] },
      { name: "claude-sonnet-5-5", efforts: ["low", "medium", "high"] },
    ],
    asks: isLong ? [LONG_ASK] : [],
    permissions: isLong ? [LONG_PERMISSION] : [],
    answered: [],
    head: {
      id: s.id,
      budget_pct: null,
      auto_unavailable: null,
      standing: null,
      effort: null,
      sandbox: null,
      version: "0.4.0-dev+demo",
      title: s.title,
      state: s.state,
      branch: s.branch,
      project: s.project,
      ticket: s.ticket,
      context_pct: 46,
      cache_pct: 91,
      cost: isMain ? "$0.00" : "$1.84",
      model: "opus-5.5 · high",
      account: s.account,
      permission: "ask",
      worktree: `~/.tmrw/wt/${s.branch.replaceAll("/", "-")}`,
      journal: "sess_01JDQ7…4KX",
      host: "atlas",
    },
    turns: isLong
      ? longTurns(t0)
      : isMain
        ? [turn1(t0), turn2(t0)]
        : s.id === "c249432f"
          ? []
          : [{ ...turn1(t0), id: "t1" }],
    team: mates("waiting", ""),
    todos: todos(0),
    files: isLong
      ? [
          { path: "crates/tmrw-provider/src/gemini/wire.rs", added: 6, removed: 3 },
          { path: "crates/tmrw-provider/tests/gemini.rs", added: 20, removed: 0 },
          { path: "CHANGELOG.md", added: 1, removed: 0 },
        ]
      : [
          { path: "crates/tmrw-provider/src/gemini/wire.rs", added: 8, removed: 3 },
          { path: "crates/tmrw-provider/tests/gemini.rs", added: 34, removed: 0 },
        ],
    context: {
      total_k: 200,
      free_k: 108,
      compaction_k: 40,
      pins: ["Les commits n'ont jamais de ligne Co-Authored-By."],
      groups: [
        {
          name: "Système",
          class: 0,
          items: [
            { name: "prompt système", k: 5 },
            { name: "CLAUDE.md", k: 3 },
          ],
        },
        {
          name: "Outils",
          class: 1,
          items: [
            { name: "définitions d'outils", k: 9 },
            { name: "MCP chrome-devtools", k: 3 },
          ],
        },
        {
          name: "Historique",
          class: 2,
          items: [
            { name: "tour 1", k: 26 },
            { name: "tour 2", k: 15 },
          ],
        },
        {
          name: "Fichiers lus",
          class: 3,
          items: [
            { name: "gemini/wire.rs", k: 11 },
            { name: "gemini/mod.rs", k: 8 },
            { name: "tests/gemini.rs", k: 7 },
            { name: "autres", k: 5 },
          ],
        },
      ],
    },
    queued: [],
    waiting: isMain ? { what: "lit ta demande", since: t0 } : null,
    // The main session runs on the subscription, the others on an API account.
    quota: isMain
      ? [
          {
            window: "5h",
            used_pct: 62,
            expected_pct: 40,
            reset: t0 + 3 * 3600,
            limit_at: t0 + 1600,
            level: "warning",
          },
          {
            window: "7d",
            used_pct: 18,
            expected_pct: 40,
            reset: t0 + 4 * 86400,
            limit_at: null,
            level: "ok",
          },
        ]
      : undefined,
  };
}

/** The live turn of the main session, as timed changes. */
export function liveScript(): { at: number; change: DetailChange }[] {
  const t = (id: string, index: number, block: Block): DetailChange => ({
    op: "block_set",
    turn: id,
    index,
    block,
  });
  const step = (s: Step): Block => ({ block: "step", step: s });
  return [
    {
      at: 1500,
      change: { op: "waiting_set", waiting: { what: "cherche les décodeurs UTF-8", since: now() } },
    },
    {
      at: 2500,
      change: t("t2", 0, {
        block: "intent",
        text: "Vérifie la coupure au milieu d'un caractère UTF-8, puis lance clippy.",
      }),
    },
    {
      at: 2600,
      change: {
        op: "team_set",
        team: mates("working", "va chercher les autres décodeurs SSE").map((m) =>
          m.id === "explore" ? { ...m, state: "working" as const } : m,
        ),
      },
    },
    {
      at: 3500,
      change: t(
        "t2",
        1,
        step({
          id: "u1",
          kind: "grep",
          title: "Grep `from_utf8` dans `crates/tmrw-provider`",
          summary: null,
          added: null,
          removed: null,
          status: "running",
          body: [],
        }),
      ),
    },
    {
      at: 5000,
      change: t(
        "t2",
        1,
        step({
          id: "u1",
          kind: "grep",
          title: "Grep `from_utf8` dans `crates/tmrw-provider`",
          summary: "5 résultats",
          added: null,
          removed: null,
          status: "done",
          body: [
            {
              part: "text",
              text: "2 dans `gemini/wire.rs`, 3 dans les tests. Le décodeur garde déjà la fin invalide (`keep_tail`).",
            },
          ],
        }),
      ),
    },
    {
      at: 5600,
      change: t("t2", 2, {
        block: "text",
        text: "Le cas est couvert par `keep_tail`, mais aucun test ne coupe au milieu d'un caractère multi-octets. J'en ajoute un.",
      }),
    },
    {
      at: 7000,
      change: t(
        "t2",
        3,
        step({
          id: "u2",
          kind: "edit",
          title: "Edit `tests/gemini.rs` · test `utf8_split_across_chunks`",
          summary: null,
          added: 18,
          removed: null,
          status: "done",
          body: [
            { part: "text", text: "Coupe « é » et « 日 » à chaque octet et vérifie le texte reconstitué." },
          ],
        }),
      ),
    },
    {
      at: 7100,
      change: {
        op: "files_set",
        files: [
          { path: "crates/tmrw-provider/src/gemini/wire.rs", added: 8, removed: 3 },
          { path: "crates/tmrw-provider/tests/gemini.rs", added: 52, removed: 0 },
        ],
      },
    },
    { at: 7200, change: { op: "todos_set", todos: todos(1) } },
    {
      at: 8200,
      change: t(
        "t2",
        4,
        step({
          id: "u3",
          kind: "bash",
          title: "Bash `cargo clippy --workspace --all-targets -- -D warnings`",
          summary: null,
          added: null,
          removed: null,
          status: "running",
          body: [{ part: "terminal", lines: [{ kind: "plain", text: "    Checking tmrw-provider v0.0.0" }] }],
        }),
      ),
    },
    {
      at: 11000,
      change: t(
        "t2",
        4,
        step({
          id: "u3",
          kind: "bash",
          title: "Bash `cargo clippy --workspace --all-targets -- -D warnings`",
          summary: "aucun avertissement · 34 s",
          added: null,
          removed: null,
          status: "done",
          body: [
            {
              part: "terminal",
              lines: [
                { kind: "plain", text: "    Checking tmrw-provider v0.0.0" },
                { kind: "ok", text: "    Finished `dev` profile in 33.8s" },
              ],
            },
          ],
        }),
      ),
    },
    { at: 11200, change: { op: "todos_set", todos: todos(2) } },
    { at: 11300, change: { op: "team_set", team: mates("done", "décodeurs SSE relus") } },
    {
      at: 11500,
      change: {
        op: "recap_set",
        turn: "t2",
        recap: { files: 1, tests: "clippy sans avertissement", secs: 41, cost: "1 % de 5 h", proofs: [] },
      },
    },
    { at: 11600, change: { op: "waiting_set", waiting: null } },
  ];
}

export type { DetailDelta };

// GIF de l'autonomie en action pour le README : l'écran /autonomie avec les données de démonstration, un élément qui
// avance de l'étape « à faire » à « livré ». Chrome sans tête, une image par étape, assemblage par ffmpeg.
// Usage : node e2e/gif.ts [--out ../../docs/assets/media/autonomy-pipeline.gif] [--frames dossier] [--chrome google-chrome]
import { execFileSync } from "node:child_process";
import { mkdirSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { bench } from "./cdp.ts";

const { values } = parseArgs({
  options: {
    chrome: { type: "string", default: "google-chrome" },
    out: { type: "string", default: "../../docs/assets/media/autonomy-pipeline.gif" },
    frames: { type: "string", default: "shots/gif" },
  },
});
const ITEM = "k7m2";
/** The steps the item goes through and how long each stays on screen (seconds). */
const STEPS: [string, number][] = [
  ["todo", 1.6],
  ["questions", 2],
  ["building", 2.6],
  ["checking", 2.2],
  ["review", 2.6],
  ["done", 2.6],
];
mkdirSync(values.frames as string, { recursive: true }); // `shots/` is ignored by git

// Runs in the page before the client: the backlog and the snapshot say the item is at the step in localStorage.
const PATCH = `(() => {
  const real = window.fetch.bind(window);
  const edit = {
    todo: { status: "todo", assignee: "agent", proven: false, session: "none" },
    questions: { status: "doing", assignee: "you", proven: false, session: "none" },
    building: { status: "doing", assignee: "agent", proven: false, session: "working" },
    checking: { status: "doing", assignee: "agent", proven: true, session: "working" },
    review: { status: "test", assignee: "you", proven: true, session: "done" },
    done: { status: "done", assignee: "agent", proven: true, session: "done" },
  };
  window.fetch = async (input, init) => {
    const res = await real(input, init);
    const url = typeof input === "string" ? input : input.url;
    const e = edit[localStorage.getItem("gif.step") || "todo"];
    if (!/\\/api\\/(backlog|snapshot)(\\?|$)/.test(url)) return res;
    const body = await res.json();
    for (const i of body.items ?? []) {
      if (i.id !== "${ITEM}") continue;
      i.status = e.status;
      i.assignee = e.assignee;
      i.criteria = [{ text: "Le client paie par carte", proof: e.proven ? "ok" : null }];
    }
    if (body.sessions)
      body.sessions = body.sessions.flatMap((s) => {
        if (!String(s.ticket).endsWith("item:${ITEM}")) return [s];
        if (e.session === "none") return [];
        return [{ ...s, state: e.session, ended_at: e.session === "done" ? s.started_at + 240 : null, doing: e.session === "done" ? null : s.doing }];
      });
    return new Response(JSON.stringify(body), { status: res.status, headers: res.headers });
  };
})()`;

await bench({ chrome: values.chrome as string, scenario: "agents" }, async (page) => {
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: "localStorage.setItem('tmrw.locale', 'fr')",
  });
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: PATCH });
  await page.view(1440, true);
  let n = 0;
  for (const [step] of STEPS) {
    await page.eval(`localStorage.setItem("gif.step", "${step}")`).catch(() => {});
    await page.open("/autonomie");
    await page.eval(`localStorage.setItem("gif.step", "${step}")`);
    await page.open("/autonomie");
    await page.settle(800);
    // The item's row open, so its work (the assistant at it, its sessions) shows under the step.
    await page.eval(
      `[...document.querySelectorAll(".au-it")].find((b) => b.textContent.includes("Page de paiement"))?.click()`,
    );
    await page.settle(400);
    // Only the screen's content: the pipeline and the item's work, without the sidebar.
    const clip = { x: 256, y: 76, width: 1128, height: 740, scale: 1 };
    const shot = await page.send("Page.captureScreenshot", { format: "png", clip });
    const data = (shot.result as { data?: string } | undefined)?.data;
    if (!data) throw new Error(`pas de capture de l'étape ${step}`);
    writeFileSync(join(values.frames as string, `f${n++}-${step}.png`), Buffer.from(data, "base64"));
  }
});

// One palette for all images, then the loop: each image stays its own duration.
const dir = values.frames as string;
const list = STEPS.map(([step, secs], i) => `file 'f${i}-${step}.png'\nduration ${secs}`).join("\n");
writeFileSync(
  join(dir, "list.txt"),
  `${list}\nfile 'f${STEPS.length - 1}-${STEPS[STEPS.length - 1]?.[0]}.png'\n`,
);
execFileSync(
  "ffmpeg",
  [
    "-y",
    "-v",
    "error",
    "-f",
    "concat",
    "-safe",
    "0",
    "-i",
    join(dir, "list.txt"),
    "-vf",
    "fps=10,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96:stats_mode=diff[p];[b][p]paletteuse=dither=none",
    "-loop",
    "0",
    values.out as string,
  ],
  { stdio: "inherit" },
);
console.log(`ok : ${values.out} (${(statSync(values.out as string).size / 1024).toFixed(0)} Ko)`);

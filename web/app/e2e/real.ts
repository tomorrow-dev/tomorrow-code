// Parcours du web réel : le daemon `tmrw` construit avec le front (`--features web`), lancé sur une machine jetable
// (`world.ts` : HOME et XDG isolés, projet git, modèle scripté local) derrière un relais TCP que le banc peut couper,
// et Chrome sans tête qui s'y appaire.
// 1. Session (parcours 4 de docs/internal/stabilization.md) : ouvrir une session depuis « Nouvelle session », le modèle
//    des réglages affiché ; écrire, suivre le flux morceau par morceau ; un message après la fin d'un tour part au lieu
//    de rester en file ; défilement laissé au lecteur pendant le flux, suivi en bas ; coupure réseau puis reprise sans
//    rechargement ; changement de modèle affiché et pris par le tour suivant, gardé après rechargement.
// 2. Backlog (parcours 16) : un élément créé en CLI puis accepté, un autre créé depuis Travail ; état « Fait » posé depuis
//    la fiche (gardé deux battements plus tard, `done_at` posé), état posé en CLI vu par la page en moins d'une seconde,
//    déplacement et rangs des fichiers, `backlog check` muet, aucun commit, `ready` sans cadrage refusé.
// 3. Chaque page, une fois par largeur : console (garde de `bench`), débordement, bandeau « Hors ligne » et délai du
//    premier rendu (le contenu de `main` ou du fil de session est là en moins de `FIRST_RENDER_MS`).
// Usage : node e2e/real.ts [--tmrw target/debug/tmrw (défaut : $TMRW_BIN)] [--chrome google-chrome]
// KEEP=1 garde la machine jetable, VERBOSE=1 date chaque étape.
import { connect, createServer, type Socket } from "node:net";
import { parseArgs } from "node:util";
import { bench, type Page, sleep } from "./cdp.ts";
import { overflowing, WIDTHS } from "./probes.ts";
import { defaultBinary, MODELS, startWorld, type World } from "./world.ts";

/** What a page may take to show its content, in ms: the stall of the audit was 30 s, a loaded machine adds a few seconds. */
const FIRST_RENDER_MS = 5000;
/** How long the offline banner is watched on a page left alone, in s. */
const IDLE_S = 30;
/** How long the network stays cut: past the 4 s after which the page takes a new snapshot. */
const CUT_MS = 6000;

const { values } = parseArgs({
  options: {
    tmrw: { type: "string" },
    chrome: { type: "string", default: "google-chrome" },
  },
});

const step = (what: string) => {
  if (process.env.VERBOSE) console.error(`${new Date().toISOString()} ${what}`);
};

/** A relay between the browser and the daemon: `cut` drops every connection and refuses new ones for a while. */
async function relay(
  target: string,
): Promise<{ origin: string; cut(ms: number): Promise<void>; close(): void }> {
  const { hostname, port } = new URL(target);
  const sockets = new Set<Socket>();
  let refusing = false;
  const server = createServer((client) => {
    if (refusing) return client.destroy();
    const upstream = connect(Number(port), hostname);
    for (const [a, b] of [
      [client, upstream],
      [upstream, client],
    ] as const) {
      sockets.add(a);
      a.pipe(b);
      a.on("error", () => b.destroy());
      a.on("close", () => {
        sockets.delete(a);
        b.destroy();
      });
    }
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const { port: own } = server.address() as { port: number };
  return {
    origin: `http://127.0.0.1:${own}`,
    async cut(ms) {
      refusing = true;
      for (const s of sockets) s.destroy();
      await sleep(ms);
      refusing = false;
    },
    close() {
      for (const s of sockets) s.destroy();
      server.close();
    },
  };
}

/** Waits until `check` returns something truthy, up to `ms`; throws `what` otherwise. */
async function until<T>(what: string, check: () => Promise<T>, ms = 20_000): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() > end) throw new Error(`${what} : pas après ${ms / 1000} s`);
    await sleep(100);
  }
}

/** Types `text` in the field `selector` and sends it with Enter, as a person would. */
async function write(page: Page, selector: string, text: string): Promise<void> {
  await until(`champ ${selector}`, () =>
    page.eval<boolean>(
      `(() => { const f = document.querySelector(${JSON.stringify(selector)}); f?.focus(); return !!f && document.activeElement === f; })()`,
    ),
  );
  await page.send("Input.insertText", { text });
  for (const type of ["keyDown", "keyUp"])
    await page.send("Input.dispatchKeyEvent", {
      type,
      key: "Enter",
      code: "Enter",
      windowsVirtualKeyCode: 13,
      ...(type === "keyDown" ? { text: "\r" } : {}),
    });
}

const FIELD = ".dock textarea";
/** The text of the turn that answers the message tagged `tag`, empty while it is not there. */
const answer = (page: Page, tag: string) =>
  page.eval<string>(
    `[...document.querySelectorAll('.feed .turn')].map((t) => t.innerText).find((t) => t.includes('Réponse ${tag}')) ?? ''`,
  );
const done = (page: Page, tag: string) =>
  until(`fin de la réponse ${tag}`, async () => (await answer(page, tag)).includes(`Fin ${tag}`));
/** What the model pill under the input shows. */
const pill = (page: Page) =>
  page.eval<string>(`document.querySelector('.dock .cmp-bar .pill')?.innerText ?? ''`);
/** The turn is over: the session waits for the person (no « Stop » button). */
const idle = (page: Page) =>
  until("fin du tour", () =>
    page.eval<boolean>(
      `![...document.querySelectorAll('.s-head .btn')].some((b) => /Arrêter|Stop/.test(b.innerText))`,
    ),
  );

/** Parcours 4: one session, from its opening to a change of model. Returns the problems seen. */
async function session(
  page: Page,
  world: World,
  cut: (ms: number) => Promise<void>,
  allow: RegExp[],
): Promise<string[]> {
  const problems: string[] = [];
  const check = (ok: boolean, what: string) => {
    if (!ok) problems.push(`session : ${what}`);
  };
  const other = MODELS[1].split("/")[1] ?? "";

  step("ouverture d'une session depuis /new");
  await page.open("/new");
  await page.settle();
  await write(page, ".pg-nouvelle textarea", "m1 Bonjour");
  // A first session in a folder asks whether it is trusted, as Claude Code does.
  await until("la confiance dans le dossier", () =>
    page.eval<boolean>(`(() => {
      const yes = document.querySelector('[aria-labelledby=trust-title] .btn.primary');
      yes?.click();
      return !!yes || new URLSearchParams(location.search).has('s');
    })()`),
  );
  const id = await until("la page de la session s'ouvre", () =>
    page.eval<string>("new URLSearchParams(location.search).get('s') ?? ''"),
  );
  await done(page, "m1");
  const shown = await pill(page);
  check(
    new RegExp(MODELS[0].split("/")[1] ?? "", "i").test(shown),
    `modèle affiché « ${shown} », attendu ${MODELS[0]}`,
  );
  await idle(page);
  // The page is never reloaded below: a mark set here must still be there after the cut.
  await page.eval("window.__kept = true");

  step("flux : un message après la fin du tour part, sa réponse arrive morceau par morceau");
  await write(page, FIELD, "m2 lignes:20 lent:80");
  const lengths = new Set<number>();
  await until(
    "fin de la réponse m2",
    async () => {
      const text = await answer(page, "m2");
      if (text) lengths.add(text.length);
      return text.includes("Fin m2");
    },
    30_000,
  );
  check(lengths.size >= 10, `réponse m2 affichée en ${lengths.size} fois seulement (flux par à-coups)`);
  check(
    (await page.eval<number>("document.querySelectorAll('.queued').length")) === 0,
    "un message reste en file après la fin du tour",
  );
  await idle(page);

  step("défilement : laissé au lecteur pendant le flux, suivi en bas");
  await write(page, FIELD, "m3 lignes:40 lent:60");
  await until(
    "la page défile",
    async () =>
      (await answer(page, "m3")).includes("Ligne 10 ") &&
      page.eval<boolean>("document.scrollingElement.scrollHeight > innerHeight + 400"),
  );
  await page.eval("scrollTo(0, 200)");
  let moved = 0;
  for (let i = 0; i < 20; i++) {
    await sleep(100);
    moved = Math.max(moved, Math.abs((await page.eval<number>("scrollY")) - 200));
  }
  check(moved <= 2, `la page a bougé de ${moved} px pendant la lecture`);
  await page.eval("scrollTo(0, document.scrollingElement.scrollHeight)");
  await done(page, "m3");
  await sleep(300);
  const gap = await page.eval<number>("document.scrollingElement.scrollHeight - scrollY - innerHeight");
  check(gap < 120, `le bas de la page n'est pas suivi : ${Math.round(gap)} px sous l'écran`);
  await idle(page);

  step("coupure réseau pendant une réponse, puis reprise sans rechargement");
  await write(page, FIELD, "m4 lignes:30 lent:150");
  await until("début de la réponse m4", async () => (await answer(page, "m4")).includes("Ligne 2 "));
  // What the cut does to the browser's requests: expected while the network is down and the page comes back.
  const lost =
    /requête perdue: net::ERR_(EMPTY_RESPONSE|SOCKET_NOT_CONNECTED|CONNECTION_(RESET|REFUSED|CLOSED)|INCOMPLETE_CHUNKED_ENCODING)/;
  allow.push(lost);
  await cut(CUT_MS);
  try {
    await until(
      "reprise de la réponse m4 sans recharger",
      async () => (await answer(page, "m4")).includes("Fin m4"),
      30_000,
    );
  } catch (e) {
    problems.push(`session : ${(e as Error).message}`);
  }
  check(await page.eval<boolean>("window.__kept === true"), "la page s'est rechargée pendant la reprise");
  await idle(page);
  allow.splice(allow.indexOf(lost), 1);

  step("changement de modèle");
  await page.eval(`document.querySelector('.dock .cmp-bar .pill')?.click()`);
  const picked = await page.eval<boolean>(`(() => {
    const o = [...document.querySelectorAll('.dock .cmp-bar [role=listbox] .opt')].find((x) => /${other}/i.test(x.innerText));
    o?.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    return !!o;
  })()`);
  check(picked, `${MODELS[1]} absent du choix de modèle`);
  if (picked) {
    try {
      await until(`le modèle ${MODELS[1]} s'affiche`, async () =>
        new RegExp(other, "i").test(await pill(page)),
      );
    } catch (e) {
      problems.push(`session : ${(e as Error).message} (affiché « ${await pill(page)} »)`);
    }
    await write(page, FIELD, "m5 après le changement");
    await done(page, "m5");
    const asked = world.asked.filter((a) => a.prompt.includes("m5")).map((a) => a.model);
    check(
      asked.length > 0 && asked.every((m) => MODELS[1].endsWith(m)),
      `le tour m5 est parti sur ${asked.join(", ") || "rien"}`,
    );
    await idle(page);
    check(
      new RegExp(other, "i").test(await pill(page)),
      `après le tour, modèle affiché « ${await pill(page)} »`,
    );
    await page.open(`/session?s=${id}`);
    await page.settle();
    check(
      new RegExp(other, "i").test(await pill(page)),
      `après rechargement, modèle affiché « ${await pill(page)} »`,
    );
  }
  // The older turns are built as the reader scrolls up to them.
  for (
    let i = 0;
    i < 40 && (await page.eval<number>("document.querySelectorAll('.feed .lazy-ph').length"));
    i++
  ) {
    await page.eval("scrollTo(0, 0)");
    await sleep(100);
  }
  const thread = await page.eval<string>("document.querySelector('.feed')?.innerText ?? ''");
  for (const tag of ["m1", "m2", "m3", "m4", "m5"])
    check(thread.includes(`Fin ${tag}`), `${tag} absent du fil rechargé`);
  return problems;
}

/** How long the page may take to show a change made behind its back, in ms (the daemon watches every 250 ms). */
const LIVE_MS = 1000;

/** Parcours 16: items made, set and ordered from the CLI and from Travail, on the real daemon. Returns the problems seen. */
async function backlog(page: Page, world: World): Promise<string[]> {
  const problems: string[] = [];
  const check = (ok: boolean, what: string) => {
    if (!ok) problems.push(`backlog : ${what}`);
  };
  const field = (id: string, name: string) =>
    new RegExp(`^${name}: *"?([^"\\n]*)"?$`, "m").exec(world.backlogFile(id))?.[1] ?? "";
  /** Each line of the list as `id|column|text`. */
  const lines = () =>
    page.eval<string[]>(
      `[...document.querySelectorAll('.wk-line[data-id]')].map((l) => l.dataset.id + '|' + (l.closest('[data-col]')?.dataset.col ?? '') + '|' + l.innerText.replace(/\\s+/g, ' '))`,
    );
  /** The time the page takes to show a line `id` whose column and text match `shown`, in ms; -1 past LIVE_MS. */
  const shows = async (id: string, shown: RegExp) => {
    const start = Date.now();
    while (Date.now() - start <= LIVE_MS) {
      if ((await lines()).some((l) => l.startsWith(`${id}|`) && shown.test(l))) return Date.now() - start;
      await sleep(25);
    }
    return -1;
  };
  const items = () =>
    page.eval<{ id: string; title: string; status: string; done_at: number | null }[]>(
      `fetch('/api/backlog').then((r) => r.json()).then((b) => b.items)`,
    );
  const command = (cmd: object) =>
    page.eval<boolean>(
      `fetch('/api/commands', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(${JSON.stringify(cmd)}) }).then((r) => r.ok)`,
    );

  await page.open("/work?v=list");
  await page.settle();

  // 1. The CLI makes an item and accepts it: the open page shows it without a reload.
  const cli = /\b(\w{4}):/.exec(world.tmrw("backlog", "add", "Ticket CLI"))?.[1] ?? "";
  check(cli !== "", "`backlog add` ne donne pas d'identifiant");
  world.tmrw("backlog", "triage", cli, "accept");
  const seen = await shows(cli, /Ticket CLI/);
  check(seen >= 0, `« Ticket CLI » pas affiché en ${LIVE_MS} ms après la commande`);

  // 2. Travail makes one: the file is there, to do.
  await page.eval(`document.querySelector('.wk-new').click()`);
  await write(page, ".wk-quick input[name=title]", "Ticket web");
  const web = await until("fichier de « Ticket web »", async () => {
    const found = (await items()).find((i) => i.title === "Ticket web");
    return found && world.backlogFile(found.id) ? found.id : "";
  });
  check(field(web, "status") === "todo", `« Ticket web » a l'état « ${field(web, "status")} », pas « todo »`);

  // 3. Travail sets « Fait » on the CLI item: the file follows at once, and keeps it two beats later.
  await until(
    `ligne de ${cli} : ${await page.eval<string>(`location.href + document.body.innerText.slice(0, 600)`)}`,
    () => page.eval<boolean>(`!!document.querySelector('.wk-line[data-id="${cli}"] button.ui-row-title')`),
  );
  await page.eval(`document.querySelector('.wk-line[data-id="${cli}"] button.ui-row-title').click()`);
  await until("fiche de l'élément", () =>
    page.eval<boolean>(`!!document.querySelector('.wk-props .wk-choice-b')`),
  );
  await page.eval(`document.querySelector('.wk-props .wk-choice-b').click()`);
  await until("menu d'état", () =>
    page.eval<boolean>(`!!document.querySelector('.wk-choice-m [role=option]')`),
  );
  await page.eval(`[...document.querySelectorAll('.wk-choice-m [role=option]')].at(-1).click()`);
  const start = Date.now();
  while (field(cli, "status") !== "done" && Date.now() - start <= LIVE_MS) await sleep(25);
  check(
    field(cli, "status") === "done",
    `état « ${field(cli, "status")} » dans le fichier ${LIVE_MS} ms après « Fait »`,
  );
  await sleep(3000);
  check(
    field(cli, "status") === "done",
    `l'état « Fait » n'est pas gardé : « ${field(cli, "status")} » 3 s après`,
  );
  const doneAt = (await items()).find((i) => i.id === cli)?.done_at;
  check(!!doneAt, "pas de date de fin (`done_at`) sur l'élément fait");

  // 4. The CLI starts the web item: the page shows « En cours ».
  world.tmrw("backlog", "status", web, "doing");
  check(
    (await shows(web, /^\w+\|doing\|/)) >= 0,
    `« Ticket web » pas dans la colonne « En cours » en ${LIVE_MS} ms après la commande (${(await lines()).find((l) => l.startsWith(`${web}|`))})`,
  );

  // 5. Order: the last of the two goes first, and the ranks of the files follow.
  const [a = "", b = ""] = [cli, web].sort((x, y) => field(x, "rank").localeCompare(field(y, "rank")));
  check(await command({ cmd: "backlog_move", id: b, before: a, after: null }), "déplacement refusé");
  await until("rangs inversés", async () => field(b, "rank") < field(a, "rank"));

  // 6. Coherence: no complaint, no commit, only `.tmrw/` changed.
  check(world.tmrw("backlog", "check").trim() === "", "`backlog check` dit quelque chose");
  check(world.git("rev-list", "--count", "HEAD").trim() === "1", "un commit a été fait");
  const dirty = world
    .git("status", "--porcelain")
    .split("\n")
    .filter((l) => l && !l.includes(".tmrw/"));
  check(dirty.length === 0, `fichiers touchés hors de .tmrw/ : ${dirty.join(", ")}`);

  // 7. A hand edit to « ready » without a framing is refused by the check.
  const hand = /\b(\w{4}):/.exec(world.tmrw("backlog", "add", "Ticket main"))?.[1] ?? "";
  world.editBacklogFile(hand, (t) => t.replace(/^status: .*$/m, "status: ready"));
  let refused = false;
  try {
    world.tmrw("backlog", "check");
  } catch {
    refused = true;
  }
  check(refused, "`backlog check` accepte un élément « ready » sans cadrage");
  return problems;
}

/** Every page, once per width: first render, overflow, offline banner, development text. */
async function pages(page: Page): Promise<string[]> {
  const problems: string[] = [];
  // Seen at any moment of the page, not only once it is calm: the banner of a stream still opening counts.
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `window.__offline = false;
      setInterval(() => {
        if ([...document.querySelectorAll(".banner")].some((b) => /^\\s*(Hors ligne|Offline|Tu es hors ligne|You.re offline)/i.test(b.textContent ?? "")))
          window.__offline = true;
      }, 20)`,
  });
  const offline = () => page.eval<boolean>("window.__offline === true");
  const snapshot = await page.eval<{ sessions: { id: string }[] }>(
    "fetch('/api/snapshot').then((r) => r.json())",
  );
  const paths = [
    "/",
    "/sessions",
    "/autonomy",
    "/work",
    "/work?v=board",
    "/work?v=timeline",
    "/work?v=milestones",
    "/work?v=triage",
    "/capacity",
    "/journal",
    "/pull-requests",
    "/extensions",
    "/settings",
    "/settings/permissions",
    "/settings/system",
    "/new",
    ...snapshot.sessions.map((s) => `/session?s=${s.id}`),
  ];
  await page.view(1440);
  for (const path of paths) {
    const start = Date.now();
    await page.open(path);
    let first = -1;
    while (Date.now() - start < 40_000) {
      const length = await page.eval<number>(
        "(document.querySelector('main, .sess')?.innerText ?? '').trim().length",
      );
      if (length > 20) {
        first = Date.now() - start;
        break;
      }
      await sleep(50);
    }
    step(`${path} premier rendu ${first} ms`);
    if (first < 0 || first > FIRST_RENDER_MS)
      problems.push(
        `${path} premier rendu ${first < 0 ? "jamais" : `${first} ms`} (> ${FIRST_RENDER_MS} ms)`,
      );
    await page.settle();
    if (await offline()) problems.push(`${path} bandeau « Hors ligne »`);
  }
  for (const width of WIDTHS) {
    await page.view(width);
    for (const path of paths) {
      await page.open(path);
      await page.settle();
      problems.push(...(await overflowing(page, path, width)));
      // Un navigateur en français sur un projet français : pas de texte de développement, pas de mot d'accueil anglais.
      const text = await page.eval<string>("document.body.innerText");
      const dev = /later batch|\[object|undefined/i.exec(text);
      if (dev) problems.push(`${width}px ${path} texte de développement « ${dev[0]} »`);
      if (/^\/(travail|reglages)?$/.test(path) && /\b(Today|Waiting|For you|Evening summary)\b/.test(text))
        problems.push(`${width}px ${path} interface restée en anglais`);
      if (await offline()) problems.push(`${width}px ${path} bandeau « Hors ligne »`);
    }
  }
  await page.view(1440);
  await page.open("/settings/system");
  for (let i = 0; i < IDLE_S; i++) {
    await sleep(1000);
    if (await offline()) {
      problems.push(`/settings/system bandeau « Hors ligne » après ${i} s au repos`);
      break;
    }
  }
  return problems;
}

const world = await startWorld(values.tmrw ?? defaultBinary());
const link = await relay(world.origin);
const problems: string[] = [];
const allow: RegExp[] = [];
let failure: unknown;
try {
  await bench(
    {
      chrome: values.chrome as string,
      scenario: "real",
      real: { origin: link.origin, pair: `/pair#${world.code}` },
      allow,
    },
    async (page) => {
      await page.send("Emulation.setLocaleOverride", { locale: "fr-FR" });
      await page.view(1440);
      try {
        problems.push(...(await session(page, world, link.cut, allow)));
        step(`parcours de session : ${problems.length ? problems.join(" | ") : "ok"}`);
      } catch (e) {
        const seen = await page.eval<string>(
          "location.href + '\\n' + document.body.innerText.slice(0, 2000)",
        );
        throw new Error(`${(e as Error).message}\npage : ${seen}`);
      }
      problems.push(...(await backlog(page, world)));
      step(`parcours backlog : ${problems.length ? problems.join(" | ") : "ok"}`);
      step("pages");
      problems.push(...(await pages(page)));
      // Said before the console guard of `bench`, which may end the process.
      for (const line of problems) console.log(line);
    },
  );
} catch (e) {
  failure = e;
} finally {
  if (failure || problems.length) console.error(`daemon :\n${world.log()}`);
  link.close();
  await world.close();
}
if (failure) throw failure;
console.log(
  problems.length
    ? `${problems.length} problème(s)`
    : "ok (session, backlog, console, débordement, hors ligne, premier rendu)",
);
process.exit(problems.length ? 1 : 0);

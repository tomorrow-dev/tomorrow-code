// A video of the autopilot at work on the demo backlog: the overview, then the sessions the agents opened.
// Run by record.sh: node autonomy.mjs <base-url> <pairing-code> <out-dir> <theme> <seconds>
// Needs MEDIA_NODE (the folder holding node_modules/playwright-core) and CHROME (a Chromium).
import { createRequire } from "node:module";
import { readdirSync, renameSync } from "node:fs";

const { chromium } = createRequire(`${process.env.MEDIA_NODE}/`)("playwright-core");
const [base, code, out, theme, seconds] = process.argv.slice(2);

const browser = await chromium.launch({ executablePath: process.env.CHROME });
const pairing = await browser.newContext({ locale: "en-US" });
const first = await pairing.newPage();
await first.goto(`${base}/pair#${code}`);
await first.waitForURL(`${base}/`);
const state = await pairing.storageState();
await pairing.close();

const size = { width: 1280, height: 800 };
const context = await browser.newContext({
  viewport: size,
  recordVideo: { dir: out, size },
  colorScheme: theme,
  locale: "en-US",
  timezoneId: "UTC",
  storageState: state,
});
const page = await context.newPage();
const end = Date.now() + Number(seconds) * 1000;
// The overview while the tickets are taken, the sessions while the agents work, the overview again for the pull requests.
const route = ["/", "/sessions", "/"];
const stay = (Number(seconds) * 1000) / (route.length * 3);
for (let step = 0; Date.now() < end; step += 1) {
  await page.goto(base + route[step % route.length]);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(stay);
}
await context.close();
await browser.close();
const video = readdirSync(out).find((name) => name.endsWith(".webm"));
renameSync(`${out}/${video}`, `${out}/autonomy-${theme}.webm`);
console.log(`${out}/autonomy-${theme}.webm`);

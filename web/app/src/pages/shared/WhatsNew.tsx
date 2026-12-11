import { createEffect, createMemo, createResource, createSignal, For, Show } from "solid-js";
import type { VersionNotes } from "../../gen/VersionNotes";
import type { WhatsNew } from "../../gen/WhatsNew";
import { locale, t } from "../../i18n";
import { getJson } from "../../net";
import { Code } from "../../rich";
import { Panel } from "../../ui/Panel";
import "./whatsNew.css";

/** The lines of news this device was told, as hashes of their text separated by spaces: each nightly is a new
 * version, so the version cannot say what was seen. */
const SEEN_KEY = "tmrw.seen-notes";
/** The key before the hashes: the last version whose news the device was told. */
const VERSION_KEY = "tmrw.seen-version";
/** What the device had seen when the page loaded: the line keeps its news until the page goes. */
const seenBefore = localStorage.getItem(SEEN_KEY);
const versionBefore = localStorage.getItem(VERSION_KEY);
const [dismissed, setDismissed] = createSignal(false);

const load = () => getJson<WhatsNew>("/api/whats-new");

/** `0.1.14-dev+abc` as `[0, 1, 14]`; `null` for anything else. */
const parse = (v: string): number[] | null => /^(\d+)\.(\d+)\.(\d+)/.exec(v)?.slice(1).map(Number) ?? null;
const cmp = (a: number[], b: number[]) =>
  (a[0] ?? 0) - (b[0] ?? 0) || (a[1] ?? 0) - (b[1] ?? 0) || (a[2] ?? 0) - (b[2] ?? 0);

const lines = (v: VersionNotes) => (locale() === "fr" ? v.fr : v.en);

/** FNV-1a of a line, 32 bits in hexadecimal. */
function hash(line: string): string {
  let h = 0x811c9dc5;
  for (const byte of new TextEncoder().encode(line)) h = Math.imul(h ^ byte, 0x01000193) >>> 0;
  return h.toString(16).padStart(8, "0");
}

const hashes = (versions: VersionNotes[]) => versions.flatMap((v) => [...v.fr, ...v.en]).map(hash);

/** The lines the device had seen, in both languages; those of the versions up to the one the older key names; `null`
 * on its first visit. */
function seenOf(n: WhatsNew): Set<string> | null {
  if (seenBefore !== null) return new Set(seenBefore.split(" "));
  const old = parse(versionBefore ?? "");
  if (!old) return null;
  return new Set(hashes(n.versions.filter((v) => cmp(parse(v.version) ?? [], old) <= 0)));
}

function Versions(props: { versions: VersionNotes[] }) {
  return (
    <For each={props.versions}>
      {(v) => (
        <section class="news-v">
          <h3 class="num">{v.version}</h3>
          <ul>
            <For each={lines(v)}>
              {(line) => (
                <li>
                  <Code text={line} />
                </li>
              )}
            </For>
          </ul>
        </section>
      )}
    </For>
  );
}

/** Once after an update, on the home: « tmrw was updated: 3 new things », the lines this device was not told yet,
 * which open in the panel. The first visit of a device only notes them. */
export function UpdateLine() {
  const [notes] = createResource(load);
  const [open, setOpen] = createSignal(false);
  createEffect(() => {
    const n = notes();
    if (!n) return;
    localStorage.setItem(SEEN_KEY, hashes(n.versions).join(" "));
    localStorage.removeItem(VERSION_KEY);
  });
  const fresh = createMemo(() => {
    const n = notes();
    const seen = n && seenOf(n);
    if (!n || !seen) return [];
    const unseen = (all: string[]) => all.filter((line) => !seen.has(hash(line)));
    return n.versions
      .map((v) => ({ ...v, fr: unseen(v.fr), en: unseen(v.en) }))
      .filter((v) => lines(v).length > 0);
  });
  const count = () => fresh().reduce((n, v) => n + lines(v).length, 0);
  return (
    <Show when={count() > 0 && !dismissed()}>
      <p class="news-line">
        <button class="linkish" type="button" onClick={() => setOpen(true)}>
          {t("news.updated", { n: count() })}
        </button>
      </p>
      <Panel
        open={open()}
        onClose={() => {
          setOpen(false);
          setDismissed(true);
        }}
        title={t("news.title")}
      >
        <Versions versions={fresh()} />
      </Panel>
    </Show>
  );
}

/** Settings › System › What's new: the news of every version, newest first. */
export function NewsHistory() {
  const [notes] = createResource(load);
  const versions = () => (notes()?.versions ?? []).filter((v) => lines(v).length > 0);
  return (
    <Show when={versions().length > 0}>
      <div class="news-history">
        <Versions versions={versions()} />
      </div>
    </Show>
  );
}

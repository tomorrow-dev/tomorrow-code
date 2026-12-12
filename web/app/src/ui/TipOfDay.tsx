import "./ui.css";
import { createSignal, onMount, Show } from "solid-js";
import { send } from "../data";
import type { TipOfDay as Tip } from "../gen/TipOfDay";
import { type Key, t } from "../i18n";
import { http } from "../net";

const TEXT: Record<string, Key> = {
  palette: "tipday.palette",
  decided: "tipday.decided",
  compat: "tipday.compat",
  phone: "tipday.phone",
  resume: "tipday.resume",
  search: "tipday.search",
  work_panel: "tipday.work_panel",
  autonomous: "tipday.autonomous",
};

async function load(place: string): Promise<Key | null> {
  try {
    const res = await http(`/api/tip?place=${place}`, undefined, { background: true });
    if (res.status !== 200) return null;
    return TEXT[((await res.json()) as Tip).id] ?? null;
  } catch {
    return null;
  }
}

const today = () => new Date().toDateString();

/** Whether the person closed the tip of `place` today: it does not come back before tomorrow. */
function closedToday(place: string): boolean {
  try {
    return localStorage.getItem(`tipday.closed.${place}`) === today();
  } catch {
    return false;
  }
}

/** The tip of the day of a page: one discreet line, closed with ×, or turned off for good. The daemon keeps
 * the day and the tips shown, for the terminal too. */
export function TipOfDay(props: { place: "work" | "sessions" }) {
  // Read after the page, never in its Suspense: the line comes when it comes.
  const [text, setText] = createSignal<Key | null>(null);
  onMount(() => {
    if (!closedToday(props.place)) void load(props.place).then(setText);
  });
  const [gone, setGone] = createSignal(false);
  const close = () => {
    setGone(true);
    try {
      localStorage.setItem(`tipday.closed.${props.place}`, today());
    } catch {
      // Without storage, the daemon still keeps the tip closed for the day.
    }
    void http("/api/tip/close", { method: "POST" }, { background: true }).catch(() => undefined);
  };
  const off = () => {
    setGone(true);
    void send({ cmd: "set_setting", scope: "global", key: "tips", value: { t: "bool", v: false } });
  };
  return (
    <Show when={!gone() && text()}>
      {(key) => (
        <p class="tipday" role="note">
          <span class="tipday-k">{t("tipday.label")}</span>
          <span class="tipday-t">{t(key())}</span>
          <button class="tipday-off" type="button" onClick={off}>
            {t("tipday.off")}
          </button>
          <button
            class="tipday-x"
            type="button"
            aria-label={t("tipday.close")}
            title={t("tipday.close")}
            onClick={close}
          >
            ×
          </button>
        </p>
      )}
    </Show>
  );
}

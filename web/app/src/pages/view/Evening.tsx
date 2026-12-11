import { For, Show } from "solid-js";
import { firstSentence } from "../../decisions";
import { duration } from "../../format";
import type { EveningSummary } from "../../gen/EveningSummary";
import { t } from "../../i18n";
import { getJson, http } from "../../net";
import { createResource } from "../../resource";
import { scopedProject } from "../../shell/scope";
import { ErrorCard } from "../../ui/ErrorCard";
import { Rich } from "../session/Rich";

const load = (scope: { p: string }): Promise<EveningSummary | "error"> =>
  getJson<EveningSummary>(`/api/summary${scope.p ? `?p=${encodeURIComponent(scope.p)}` : ""}`).catch(
    () => "error" as const,
  );

/** The card at the top of the home: what the pilot delivered over the day and the notes of the new version. */
/** The hours of the day in 24 h, plus the time already set when it is not on the hour. */
const hours = (at: string | null): string[] => {
  const all = Array.from({ length: 24 }, (_, h) => `${String(h).padStart(2, "0")}:00`);
  return at && !all.includes(at) ? [...all, at].sort() : all;
};

/** Before noon the card is the morning briefing: the same night, and what waits for the person. */
const morning = () => new Date().getHours() < 12;

export default function Evening() {
  const [data, { mutate, refetch }] = createResource(() => ({ p: scopedProject() }), load, {
    initialValue: null,
  });
  const shown = () => {
    const s = data();
    return s &&
      s !== "error" &&
      (s.delivered > 0 ||
        (morning() && s.waiting.length > 0) ||
        s.whats_new.length > 0 ||
        s.decided.length > 0 ||
        s.conflicts.length > 0)
      ? s
      : null;
  };
  const post = (url: string, body: unknown) =>
    http(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
    });
  const undo = async (id: string) => {
    await post("/api/summary/undo", { id });
    mutate((s) => (s && s !== "error" ? { ...s, decided: s.decided.filter((d) => d.id !== id) } : s));
  };
  const setAt = async (at: string | null) => {
    await post("/api/summary/at", { at });
    mutate((s) => (s && s !== "error" ? { ...s, at } : s));
  };
  const read = () => {
    mutate((s) => (s && s !== "error" ? { ...s, whats_new: [] } : s));
    void http("/api/summary/seen", { method: "POST" }, { background: true });
  };
  return (
    <Show
      when={data() !== "error"}
      fallback={<ErrorCard what={t("eve.what")} retry={() => void refetch()} />}
    >
      <Show when={shown()}>
        {(s) => (
          <section class="hm-sec hm-eve" aria-label={t("eve.title")}>
            <Show when={s().delivered > 0}>
              <h2>{t(morning() ? "eve.morning" : "eve.title")}</h2>
              <p>
                {t("eve.delivered", { n: s().delivered, first: s().first_try })}
                <Show when={s().median_delay_secs !== null}>
                  {" · "}
                  {t("eve.delay", { time: duration(s().median_delay_secs ?? 0) })}
                </Show>
                {" · "}
                {t("eve.idle", { time: duration(s().idle_secs) })}
                {" · "}
                {t("eve.cost", { usd: (s().cost_cents / 100).toFixed(2) })}
                {" · "}
                {t("eve.saved", { time: duration(s().saved_secs) })}
              </p>
            </Show>
            <Show when={morning() && s().waiting.length > 0}>
              <h2>{t("eve.waits")}</h2>
              <ul>
                <For each={s().waiting.slice(0, 3)}>
                  {(w) => (
                    <li>
                      <Rich text={w} />
                    </li>
                  )}
                </For>
                <Show when={s().waiting.length > 3}>
                  <li>{t("eve.more", { n: s().waiting.length - 3 })}</li>
                </Show>
              </ul>
            </Show>
            <Show when={s().conflicts.length > 0}>
              <h2>{t("eve.conflicts")}</h2>
              <ul>
                <For each={s().conflicts}>
                  {(c) => (
                    <li>
                      <Rich text={c.proposal} />
                    </li>
                  )}
                </For>
              </ul>
            </Show>
            <Show when={s().decided.length > 0}>
              <h2>{t("eve.decided")}</h2>
              <ul>
                <For each={s().decided}>
                  {(d) => (
                    <li>
                      <Rich text={d.text} />{" "}
                      <button class="btn sm ghost" type="button" onClick={() => void undo(d.id)}>
                        {t(d.inverse ? "eve.undo_effect" : "eve.undo_asks")}
                      </button>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
            <details class="eve-adv">
              <summary>{t("eve.advanced")}</summary>
              <label>
                {t("eve.at")}{" "}
                <select value={s().at ?? ""} onChange={(e) => void setAt(e.currentTarget.value || null)}>
                  <option value="">{t("eve.off")}</option>
                  <For each={hours(s().at)}>{(h) => <option value={h}>{h}</option>}</For>
                </select>
              </label>
            </details>
            <Show when={s().whats_new.length > 0}>
              <h2>{t("eve.new")}</h2>
              <ul>
                <For each={s().whats_new}>
                  {(line) => (
                    <li>
                      <Rich text={line} />
                    </li>
                  )}
                </For>
              </ul>
              <button class="btn sm ghost" type="button" onClick={read}>
                {t("eve.ok")}
              </button>
            </Show>
          </section>
        )}
      </Show>
    </Show>
  );
}

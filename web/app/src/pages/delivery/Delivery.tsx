import { createSignal, For, Show } from "solid-js";
import { send, state } from "../../data";
import { resolve } from "../../decisions";
import { clock, duration } from "../../format";
import type { Delivery } from "../../gen/Delivery";
import { locale, say, t } from "../../i18n";
import { createResource } from "../../resource";
import { Code } from "../../rich";
import { href, navigate, param } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { CHOICE } from "../../ui/Autonomy";
import { ErrorCard } from "../../ui/ErrorCard";
import { Rich } from "../session/Rich";
import { Part } from "../session/Step";
import "./delivery.css";
import { getJson } from "../../net";

const load = (pr: string): Promise<Delivery> => getJson(`/api/delivery?pr=${pr}`);

const money = (cents: number) =>
  `≈ ${new Intl.NumberFormat(locale(), { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(cents / 100)} $`;
const number = (n: number) => new Intl.NumberFormat(locale()).format(n);

/** The delivery of a pull request, read and decided: in the panel of Pull requests, or as its own page. */
export function DeliveryView(props: { pr: string; page?: boolean }) {
  const [data, { refetch }] = createResource(() => props.pr, load);
  const [merged, setMerged] = createSignal(false);
  const [confirming, setConfirming] = createSignal(false);
  const [sendingBack, setSendingBack] = createSignal(false);
  const [note, setNote] = createSignal("");
  const decision = () => state.decisions.find((x) => x.id === data()?.decision);
  const shot = (id: string, which: "before" | "after") =>
    `/api/backlog/proof?p=${encodeURIComponent(data()?.project ?? "")}&id=${encodeURIComponent(id)}&shot=${which}`;
  const isMerged = () => merged() || data()?.merged;
  return (
    <div class="pg-delivery">
      <Show
        when={data()}
        fallback={
          <Show
            when={!data.error}
            fallback={<ErrorCard what={t("delivery.what")} retry={() => void refetch()} />}
          >
            <div class="box">
              <div class="calm">
                <span>{data.loading ? t("state.loading") : t("delivery.missing")}</span>
              </div>
            </div>
          </Show>
        }
      >
        {(d) => (
          <>
            <Show when={props.page}>
              <a class="crumb" href={href("/pull-requests")}>
                <Icon name="left" />
                {t("nav.prs")}
              </a>
            </Show>
            <header class="page-head" style="margin-bottom:16px">
              <div>
                <Show when={props.page}>
                  <h1 class="title2" title={d().title}>
                    <Code text={d().title} />
                  </h1>
                </Show>
                <div class="tags">
                  <a class="tag mono" href="#" style="text-decoration:none">
                    <Icon name="pr" />
                    PR #{d().number}
                  </a>
                  <span class="tag mono">{d().branch} → main</span>
                  <Show when={d().ticket}>
                    <a class="tag mono" href={href("/autonomy")} style="text-decoration:none">
                      {d().ticket}
                    </a>
                  </Show>
                  <span class="tag">{d().objective}</span>
                  <span class="tag">
                    {[
                      CHOICE[d().autonomy] && t(`lvl.${CHOICE[d().autonomy]}`).toLowerCase(),
                      duration(d().secs),
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </span>
                </div>
              </div>
            </header>

            <div class="card decide">
              <Show
                when={isMerged()}
                fallback={
                  <>
                    <div class="what">
                      <span class="st att" />
                      <span>
                        <b>{t("delivery.ready")}</b> ·{" "}
                        {t("delivery.waiting", {
                          age: duration(
                            Math.max(0, Math.floor(Date.now() / 1000) - (d().waiting_since ?? 0)),
                          ),
                        })}
                      </span>
                    </div>
                    <Show when={sendingBack()}>
                      <textarea
                        name="note"
                        class="note"
                        rows="3"
                        placeholder={t("drawer.send_back_note")}
                        value={note()}
                        onInput={(e) => setNote(e.currentTarget.value)}
                      />
                    </Show>
                    <div class="acts">
                      <Show
                        when={!sendingBack()}
                        fallback={
                          <button
                            class="btn primary"
                            type="button"
                            disabled={!note().trim()}
                            onClick={() => {
                              const x = decision();
                              if (x) resolve([x], "send_back", note().trim());
                              navigate("/");
                            }}
                          >
                            {t("drawer.send_back_go")}
                          </button>
                        }
                      >
                        <Show
                          when={confirming()}
                          fallback={
                            <>
                              <button class="btn primary" type="button" onClick={() => setConfirming(true)}>
                                {t("prs.merge")}
                              </button>
                              <Show when={decision()}>
                                <button class="btn" type="button" onClick={() => setSendingBack(true)}>
                                  {t("drawer.send_back")}
                                </button>
                              </Show>
                            </>
                          }
                        >
                          <button
                            class="btn primary"
                            type="button"
                            onClick={() => {
                              void send({ cmd: "merge_pr", number: d().number });
                              setMerged(true);
                              toast(t("prs.merged", { n: d().number }), {
                                undo: () => {
                                  setMerged(false);
                                  setConfirming(false);
                                },
                              });
                            }}
                          >
                            {t("delivery.confirm")}
                          </button>
                          <button class="btn ghost" type="button" onClick={() => setConfirming(false)}>
                            {t("delivery.cancel")}
                          </button>
                        </Show>
                      </Show>
                    </div>
                  </>
                }
              >
                <div class="what">
                  <span class="st ok" />
                  <span>
                    <b>{t("delivery.merged")}</b> · {t("delivery.just_now")}
                  </span>
                </div>
                <div class="acts">
                  <a class="btn" href={href("/")}>
                    {t("delivery.back")}
                  </a>
                </div>
              </Show>
            </div>

            <p class="lead">{say(d().summary)}</p>
            <Show when={d().item && d().proof && (d().proof?.before || d().proof?.after)}>
              <section class="section">
                <div class="label">{t("delivery.shots")}</div>
                <div class="shots">
                  <For
                    each={
                      [
                        ["before", d().proof?.before],
                        ["after", d().proof?.after],
                      ] as const
                    }
                  >
                    {([which, there]) => (
                      <Show when={there}>
                        <figure>
                          <img
                            src={shot(d().item ?? "", which)}
                            alt={t(`delivery.${which}` as const)}
                            loading="lazy"
                            onError={(e) => (e.currentTarget.parentElement!.hidden = true)}
                          />
                          <figcaption>{t(`delivery.${which}` as const)}</figcaption>
                        </figure>
                      </Show>
                    )}
                  </For>
                </div>
              </section>
            </Show>

            <div class="cols">
              <div>
                <section class="section">
                  <div class="label">{t("delivery.changed")}</div>
                  <div class="card card-pad">
                    <ul class="changes">
                      <For each={d().changes}>{(c) => <li>{c}</li>}</For>
                    </ul>
                  </div>
                </section>
                <section class="section">
                  <div class="label">{t("delivery.proven")}</div>
                  <div class="card card-pad" style="padding-top:4px;padding-bottom:4px">
                    <For each={d().proofs}>
                      {(p, i) => (
                        <details class="z" open={p.open} style={i() === 0 ? "border-top:0" : undefined}>
                          <summary>
                            <span class="what">
                              <span class="ok">✓</span> <Rich text={p.label} flat />
                            </span>
                            <span class="side num">{p.summary}</span>
                          </summary>
                          <div class="body">
                            <For each={p.body}>{(b) => <Part p={b} />}</For>
                          </div>
                        </details>
                      )}
                    </For>
                  </div>
                </section>
                <section class="section">
                  <div class="label">
                    {t("delivery.files")} <span class="n">{d().files_total}</span>
                    <span class="sp" />
                    <span class="num" style="text-transform:none;letter-spacing:0">
                      <span class="plus">+{number(d().added)}</span>{" "}
                      <span class="minus">−{number(d().removed)}</span>
                    </span>
                  </div>
                  <div class="card card-pad" style="padding-top:4px;padding-bottom:4px">
                    <For each={d().files}>
                      {(f, i) => (
                        <details class="z" style={i() === 0 ? "border-top:0" : undefined}>
                          <summary>
                            <span class="what file">
                              <code>{f.path}</code>
                            </span>
                            <span class="side">
                              <span class="plus">+{f.added}</span>
                              <Show when={f.removed}>
                                <span class="minus">−{f.removed}</span>
                              </Show>
                            </span>
                          </summary>
                          <div class="body">
                            <pre class="diff">
                              <span class="hunk">{f.hunk}</span>
                              <For each={f.lines}>
                                {(l) => (
                                  <span class={l.kind === "added" ? "a" : l.kind === "removed" ? "d" : ""}>
                                    {l.text}
                                  </span>
                                )}
                              </For>
                            </pre>
                          </div>
                        </details>
                      )}
                    </For>
                    <button
                      class="more"
                      type="button"
                      style="border-top:1px solid var(--border);padding-left:0"
                    >
                      {t("delivery.more_files", { n: d().files_total - d().files.length })}
                    </button>
                  </div>
                </section>
              </div>
              <aside>
                <section class="section">
                  <div class="label">{t("delivery.cost")}</div>
                  <div class="card card-pad">
                    <div class="kv">
                      <span>{t("delivery.k.duration")}</span>
                      <span>{duration(d().secs)}</span>
                      <span>{t("cmp.pill.account")}</span>
                      <span>{d().account}</span>
                      <span>{t("delivery.k.quota")}</span>
                      <span>{d().quota}</span>
                      <span>{t("delivery.k.equiv")}</span>
                      <span>{money(d().equiv_cents)}</span>
                      <span>{t("delivery.k.cache")}</span>
                      <span>{d().cache_pct} %</span>
                      <span>{t("delivery.k.subagents")}</span>
                      <span>{d().subagents}</span>
                      <span>{t("delivery.k.retries")}</span>
                      <span>{d().retries}</span>
                    </div>
                  </div>
                </section>
                <section class="section">
                  <div class="label">{t("delivery.timeline")}</div>
                  <div class="card card-pad">
                    <ol class="tl">
                      <For each={d().timeline}>
                        {(e) => (
                          <li classList={{ key: e.key }}>
                            <span class="t">{clock(e.at)}</span>
                            <span class="dot" />
                            <span classList={{ bad: e.bad }}>{e.text}</span>
                          </li>
                        )}
                      </For>
                    </ol>
                  </div>
                </section>
              </aside>
            </div>
          </>
        )}
      </Show>
    </div>
  );
}

export default function DeliveryPage() {
  return (
    <main class="page">
      <Show when={param("pr")} keyed>
        {(n) => <DeliveryView pr={n} page />}
      </Show>
    </main>
  );
}

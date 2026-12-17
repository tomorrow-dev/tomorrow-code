import { createMemo, createSignal, For, Show } from "solid-js";
import { isEmpty, send, state } from "../../data";
import {
  duration,
  euros,
  plainTitle,
  planName,
  projectName,
  remaining,
  shortDate,
  weekday,
  weekdayLong,
} from "../../format";
import type { Account } from "../../gen/Account";
import type { AccountReport } from "../../gen/AccountReport";
import type { CapacityReport } from "../../gen/CapacityReport";
import type { Project } from "../../gen/Project";
import { locale, t } from "../../i18n";
import { createResource } from "../../resource";
import { Bold } from "../../rich";
import { href, navigate } from "../../router";
import { Icon, ProviderLogo } from "../../shell/Icon";
import { inScope, scopedProject } from "../../shell/scope";
import { hideTip, showTip, tip } from "../../tip";
import { toast } from "../../ui";
import { ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { accountActs } from "../../ui/accountActions";
import { ErrorCard } from "../../ui/ErrorCard";
import { PageHeader } from "../../ui/PageHeader";
import { projectActs } from "../../ui/projectActions";
import { Skeleton } from "../../ui/Skeleton";
import { EmptyBig } from "../shared/EmptyBig";
import { QuotaBars, subscriptionLines, WorkLeft } from "../shared/QuotaBars";
import "./capacity.css";
import { getJson } from "../../net";

const W = 520;
const H = 160;
const PAD = { l: 34, r: 4, t: 8, b: 20 };
const HOT = 85;
const FULL = 95;

const load = (scope: { p: string }): Promise<CapacityReport> =>
  getJson(`/api/capacity${scope.p ? `?p=${encodeURIComponent(scope.p)}` : ""}`);

/** Cents of dollars in euros at the rate of the settings, nothing spent included; in dollars without the rate. */
const money = (cents: number) =>
  euros(cents / 100, state.settings.eur_per_100_usd) ??
  (state.settings.eur_per_100_usd
    ? new Intl.NumberFormat(locale(), { style: "currency", currency: "EUR" }).format(0)
    : `${new Intl.NumberFormat(locale(), { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(cents / 100)} $`);

function Gauge(props: { label: string; pct: number; right: string }) {
  const cls = () => (props.pct >= FULL ? "full" : props.pct >= HOT ? "hot" : "");
  return (
    <div class="gauge">
      <div class="top">
        <span>{props.label}</span>
        <span class={`num ${cls() ? "warn" : "muted"}`}>{props.right}</span>
      </div>
      <div class={`bar ${cls()}`}>
        <i style={{ width: `${Math.min(props.pct, 100)}%` }} />
      </div>
    </div>
  );
}

function AccountCard(props: { a: Account; r: AccountReport | undefined; now: number }) {
  const a = () => props.a;
  const r = () => props.r;
  const week = () => r()?.week ?? [];
  const max = () => Math.max(...week(), 1);
  const total = () => {
    const u = a().usage;
    const sum = week().reduce((x, y) => x + y, 0);
    return u.kind === "subscription"
      ? t("cap.week_pct", { n: u.window_7d })
      : u.kind === "api"
        ? money(sum)
        : t("cap.requests", { n: sum });
  };
  const unit = () =>
    a().usage.kind === "subscription"
      ? t("cap.share_week")
      : a().usage.kind === "api"
        ? t("cap.spend")
        : t("cap.requests_label");
  const value = (v: number) =>
    a().usage.kind === "subscription"
      ? `${Math.round(v / 6)} %`
      : a().usage.kind === "api"
        ? money(v)
        : String(v);
  return (
    <div class="card acc">
      <div class="acc-head">
        <ProviderLogo provider={a().provider} />
        <b>{a().name}</b>
        <small>
          {a().provider} · {planName(a().plan)}
        </small>
        <Show when={r()?.default}>
          <span class="tag">{t("cap.default")}</span>
        </Show>
      </div>
      {(() => {
        const u = a().usage;
        if (u.kind === "subscription")
          return (
            <>
              <QuotaBars lines={subscriptionLines(u, t("cap.window5"), t("cap.window7"))} />
              <Show when={r()?.forecast_pct != null}>
                <div class="fc-line">
                  <span>{t("cap.forecast")}</span>
                  <b classList={{ warn: (r()?.forecast_pct ?? 0) >= HOT }}>
                    {Math.min(r()?.forecast_pct ?? 0, 100)} %
                    {(r()?.forecast_pct ?? 0) >= 100 ? ` · ${t("cap.full_thu")}` : ""}
                  </b>
                </div>
              </Show>
            </>
          );
        if (u.kind === "api")
          return (
            <>
              <Show
                when={u.budget_cents > 0}
                fallback={
                  <div class="gauge">
                    <div class="top">
                      <span>{t("cap.month_spend")}</span>
                      <span class="num">{money(u.spent_cents)}</span>
                    </div>
                  </div>
                }
              >
                <Gauge
                  label={t("cap.month_spend")}
                  pct={Math.round((u.spent_cents / u.budget_cents) * 100)}
                  right={`${money(u.spent_cents)} / ${money(u.budget_cents)}`}
                />
              </Show>
              <Show when={r()?.today_cents != null && r()?.stop_cents != null}>
                <p class="muted" style="font-size:var(--fs-xs);margin:8px 0 0">
                  {t("cap.today_stop", {
                    today: money(r()?.today_cents ?? 0),
                    stop: money(r()?.stop_cents ?? 0),
                  })}
                </p>
              </Show>
            </>
          );
        return (
          <Gauge
            label={t("cap.requests_today")}
            pct={Math.round((u.used / Math.max(u.limit, 1)) * 100)}
            right={t("cap.daily_reset", { used: u.used, limit: u.limit, when: t("cap.midnight") })}
          />
        );
      })()}
      <div class="hist">
        <div class="top">
          <span>{t("cap.last7")}</span>
          <span class="num">{total()}</span>
        </div>
        <div class="bars">
          <For each={week()}>
            {(v, i) => (
              <i
                classList={{ today: i() === 6 }}
                style={{ height: `${Math.max(3, (v / max()) * 100)}%` }}
                data-tip={tip(
                  `${weekday(props.now - (6 - i()) * 86400)}${i() === 6 ? ` (${t("goals.today")})` : ""}`,
                  [[unit(), value(v)]],
                )}
              />
            )}
          </For>
        </div>
        <div class="days">
          <For each={week()}>{(_, i) => <span>{weekday(props.now - (6 - i()) * 86400)}</span>}</For>
        </div>
      </div>
    </div>
  );
}

function LoadChart(props: { report: CapacityReport }) {
  const days = () => props.report.days;
  const bw = () => (W - PAD.l - PAD.r) / Math.max(days().length, 1);
  const y = (v: number) => H - PAD.b - (v / 100) * (H - PAD.t - PAD.b);
  const colors = () => state.projects.map((p) => `var(--p${p.color})`);
  const label = (k: number) => shortDate(days()[k]?.day ?? 0);
  return (
    <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t("cap.load_aria")}>
      <g class="grid">
        <For each={[0, 50, 100]}>{(v) => <line x1={PAD.l} x2={W - PAD.r} y1={y(v)} y2={y(v)} />}</For>
      </g>
      <g class="axis">
        <For each={[0, 50, 100]}>
          {(v) => (
            <text x={PAD.l - 6} y={y(v) + 3} text-anchor="end">
              {v} %
            </text>
          )}
        </For>
        <For each={[0, 10, 20, days().length - 1]}>
          {(k) => (
            <text
              x={PAD.l + k * bw() + bw() / 2}
              y={H - 4}
              text-anchor={k ? (k === days().length - 1 ? "end" : "middle") : "start"}
            >
              {k === days().length - 1 ? t("cap.today_short") : label(k)}
            </text>
          )}
        </For>
      </g>
      <For each={days()}>
        {(d, k) => {
          const total = d.shares.reduce((x, v) => x + v, 0);
          let acc = 0;
          return (
            <g
              data-tip={tip(label(k()), [
                ...state.projects.map(
                  (p, j) => [projectName(p.id), `${d.shares[j] ?? 0} %`] as [string, string],
                ),
                [t("cap.total"), t("goals.of_capacity", { n: total })],
              ])}
            >
              <rect class="hit" x={PAD.l + k() * bw()} y={PAD.t} width={bw()} height={H - PAD.t - PAD.b} />
              <For each={d.shares}>
                {(v, j) => {
                  const y0 = y(acc);
                  acc += v;
                  const y1 = y(acc);
                  return v ? (
                    <rect
                      class="seg-bar"
                      x={PAD.l + k() * bw() + 1}
                      y={y1}
                      width={bw() - 2}
                      height={y0 - y1}
                      rx="1.5"
                      fill={colors()[j()]}
                      opacity={k() === days().length - 1 ? 1 : 0.8}
                    />
                  ) : null;
                }}
              </For>
            </g>
          );
        }}
      </For>
    </svg>
  );
}

function HitChart(props: { report: CapacityReport }) {
  const days = () => props.report.days;
  // The axis goes down to the lowest day in steps of 10 points, never under 0: a day at 0 % stays inside the frame.
  const lo = () => Math.min(70, Math.floor(Math.min(...days().map((d) => d.hit_tenths / 10), 70) / 10) * 10);
  const hi = 100;
  const ticks = () => [lo(), Math.round((lo() + hi) / 2), hi];
  const x = (k: number) => PAD.l + (k / Math.max(days().length - 1, 1)) * (W - PAD.l - PAD.r);
  const y = (v: number) =>
    H - PAD.b - (Math.min(Math.max(v - lo(), 0), hi - lo()) / (hi - lo())) * (H - PAD.t - PAD.b);
  const pts = () => days().map((d, k) => `${x(k).toFixed(1)},${y(d.hit_tenths / 10).toFixed(1)}`);
  const [cursor, setCursor] = createSignal<number | null>(null);
  const label = (k: number) => shortDate(days()[k]?.day ?? 0);
  return (
    <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t("cap.hit_aria")}>
      <g class="grid">
        <For each={ticks()}>{(v) => <line x1={PAD.l} x2={W - PAD.r} y1={y(v)} y2={y(v)} />}</For>
      </g>
      <g class="axis">
        <For each={ticks()}>
          {(v) => (
            <text x={PAD.l - 6} y={y(v) + 3} text-anchor="end">
              {v} %
            </text>
          )}
        </For>
        <For each={[0, 10, 20, days().length - 1]}>
          {(k) => (
            <text x={x(k)} y={H - 4} text-anchor={k ? (k === days().length - 1 ? "end" : "middle") : "start"}>
              {label(k)}
            </text>
          )}
        </For>
      </g>
      <Show when={lo() < 85}>
        <line class="ref" x1={PAD.l} x2={W - PAD.r} y1={y(85)} y2={y(85)} />
        <text class="ref-label" x={W - PAD.r} y={y(85) - 4} text-anchor="end">
          {t("cap.target85")}
        </text>
      </Show>
      <path
        class="area"
        d={`M${pts()[0]} L${pts().join(" L")} L${x(days().length - 1)},${H - PAD.b} L${x(0)},${H - PAD.b} Z`}
      />
      <polyline class="line" points={pts().join(" ")} />
      <Show when={cursor() !== null}>
        <line class="cross" x1={x(cursor() ?? 0)} x2={x(cursor() ?? 0)} y1={PAD.t} y2={H - PAD.b} />
        <circle
          class="dot"
          cx={x(cursor() ?? 0)}
          cy={y((days()[cursor() ?? 0]?.hit_tenths ?? 0) / 10)}
          r="4"
        />
      </Show>
      <rect
        class="hit"
        x={PAD.l}
        y={PAD.t}
        width={W - PAD.l - PAD.r}
        height={H - PAD.t - PAD.b}
        onPointerMove={(e) => {
          const svg = (e.currentTarget as SVGRectElement).ownerSVGElement as SVGSVGElement;
          const r = svg.getBoundingClientRect();
          const vx = ((e.clientX - r.left) / r.width) * W;
          const k = Math.max(
            0,
            Math.min(
              days().length - 1,
              Math.round(((vx - PAD.l) / (W - PAD.l - PAD.r)) * (days().length - 1)),
            ),
          );
          setCursor(k);
          showTip(
            tip(label(k), [[t("cap.hit_rate"), `${((days()[k]?.hit_tenths ?? 0) / 10).toFixed(1)} %`]]),
            e.clientX,
            e.clientY,
          );
        }}
        onPointerLeave={() => {
          setCursor(null);
          hideTip();
        }}
      />
    </svg>
  );
}

/** The one answer of the page: how much of the week is left, when it renews, and what to do if it runs short. */
function Hero(props: { rep: CapacityReport }) {
  const left = () => Math.max(0, 100 - props.rep.week_pct);
  const sub = () => state.accounts.find((a) => a.usage.kind === "subscription")?.usage;
  const windows = () => {
    const u = sub();
    return u?.kind === "subscription" ? subscriptionLines(u, "5h", "7d") : [];
  };
  const renews = () => {
    const u = sub();
    return u?.kind === "subscription" ? u.window_7d_resets_at : 0;
  };
  const al = () => props.rep.alert;
  const target = () => al()?.target;
  const level = () => (left() < 5 ? "full" : left() < 20 ? "hot" : "");
  return (
    <section class="card use-hero">
      <Show
        when={props.rep.week_pct > 0}
        fallback={
          <>
            <h2>
              {props.rep.week_cents > 0
                ? t("cap.spent_week", { n: money(props.rep.week_cents) })
                : t("cap.unused")}
            </h2>
            <p class="muted">{t("cap.unused_h")}</p>
            <a class="btn primary" href={href("/new")}>
              {t("cap.start")}
            </a>
          </>
        }
      >
        <b class="big">{left()} %</b>
        <p class="use-of">{t("cap.left")}</p>
        <Show when={renews() > 0}>
          <p class="muted">{t("cap.renews", { day: weekdayLong(renews()), in: remaining(renews()) })}</p>
        </Show>
        <div class={`bar ${level()}`} role="img" aria-label={t("cap.left_aria", { n: left() })}>
          <i style={{ width: `${left()}%` }} />
        </div>
        <WorkLeft lines={windows()} class="use-pace muted" />
        <Show when={props.rep.full_at}>
          <p class="use-alert">{t("cap.short", { day: weekdayLong(props.rep.full_at ?? 0) })}</p>
          <Show when={al()}>
            <button
              class="btn"
              type="button"
              onClick={() => {
                const a = al();
                if (!a) return;
                void send({ cmd: "switch_account", from: a.account, to: a.target });
                toast(t("cap.switched", { n: a.sessions, target: a.target }), {
                  undo: () => toast(t("cap.undone")),
                });
              }}
            >
              {t("cap.slow", { target: target() ?? "" })}
            </button>
          </Show>
        </Show>
      </Show>
    </section>
  );
}

export default function Capacity() {
  const [report, { refetch }] = createResource(() => ({ p: scopedProject() }), load);
  const now = () => Math.floor(Date.now() / 1000);
  const r = () => report();
  const avgLoad = createMemo(() => {
    const d = r()?.days ?? [];
    return d.length
      ? Math.round(d.reduce((s, x) => s + x.shares.reduce((a, b) => a + b, 0), 0) / d.length)
      : 0;
  });
  const avgHit = createMemo(() => {
    const d = r()?.days ?? [];
    return d.length
      ? (d.reduce((s, x) => s + x.hit_tenths, 0) / d.length / 10)
          .toFixed(1)
          .replace(".", locale() === "fr" ? "," : ".")
      : "0";
  });
  const projectMenu = useActionMenu<Project>(projectActs);
  const accountMenu = useActionMenu<Account>(accountActs);
  const alertAccount = () => state.accounts.find((a) => a.id === r()?.alert?.account);

  return (
    <main class="page ui-page pg-capacite">
      <Show when={projectMenu.menu()}>
        {(m) => <ActionMenu at={m()} acts={projectActs(m().of)} close={projectMenu.close} />}
      </Show>
      <Show when={accountMenu.menu()}>
        {(m) => <ActionMenu at={m()} acts={accountActs(m().of)} close={accountMenu.close} />}
      </Show>
      <PageHeader title={t("nav.capacity")} />
      <div class="ui-scroll">
        <Show when={report.error}>
          <ErrorCard what={t("cap.what")} retry={() => void refetch()} />
        </Show>
        <Show
          when={!isEmpty()}
          fallback={
            <>
              <EmptyBig
                title={t("empty.capacity")}
                text={t("empty.capacity_d")}
                actions={[{ label: t("empty.capacity_act"), run: () => navigate("/settings") }]}
              />
            </>
          }
        >
          <Show when={report.loading && !r()}>
            <div class="card use-hero" aria-busy="true">
              <Skeleton width="30%" height="48px" />
              <Skeleton width="60%" />
              <Skeleton width="100%" height="10px" />
            </div>
          </Show>
          <Show when={r()}>
            {(rep) => (
              <>
                <Hero rep={rep()} />
                <Show when={state.projects.length > 1}>
                  <div class="section">
                    <div class="label">{t("cap.by_project")}</div>
                    <div class="card projs">
                      <For each={rep().projects.filter((p) => inScope(p.project))}>
                        {(p) => {
                          const pr = () => state.projects.find((x) => x.id === p.project);
                          return (
                            <div class="pj" {...(pr() ? projectMenu.on(pr() as Project) : {})}>
                              <span class="nm">
                                <span class={`pdot p${pr()?.color ?? 0}`} />
                                {projectName(p.project)}
                              </span>
                              <span class="tr">
                                <i style={{ width: `${p.pct}%` }} />
                              </span>
                              <span class="num">{p.pct} %</span>
                              <small>{p.note}</small>
                            </div>
                          );
                        }}
                      </For>
                    </div>
                  </div>
                </Show>

                <details class="use-detail">
                  <summary>
                    <Icon name="right" />
                    {t("cap.detail")}
                  </summary>
                  <div class="actions">
                    <a class="btn ghost" href={href("/settings")}>
                      {t("cap.order")}
                    </a>
                    <button class="btn" type="button" onClick={() => toast(t("cap.add_hint"))}>
                      {t("cap.add")}
                    </button>
                  </div>

                  <div class="label">
                    {t("cap.accounts")} <span class="n">{state.accounts.length}</span>
                    <span class="sp" />
                    <button
                      class="btn sm ghost"
                      type="button"
                      aria-pressed={state.settings.auto_switch}
                      onClick={() => {
                        const next = !state.settings.auto_switch;
                        void send({ cmd: "set_auto_switch", enabled: next });
                        toast(next ? t("accounts.switch_on") : t("accounts.switch_off"));
                      }}
                    >
                      {t("accounts.auto_switch")} ·{" "}
                      {state.settings.auto_switch ? t("accounts.active") : t("accounts.cut")}
                    </button>
                  </div>
                  <div class="accs">
                    <For each={state.accounts}>
                      {(a) => (
                        <div style={{ display: "contents" }} {...accountMenu.on(a)}>
                          <AccountCard a={a} r={rep().accounts.find((x) => x.account === a.id)} now={now()} />
                        </div>
                      )}
                    </For>
                  </div>

                  <div class="section">
                    <div class="label">{t("cap.last30")}</div>
                    <div class="charts">
                      <div class="card card-pad">
                        <div class="chart-head">
                          <b>{t("cap.load_day")}</b>
                          <span class="num">{t("cap.avg", { n: avgLoad() })}</span>
                        </div>
                        <div class="legend" style="margin:-4px 0 8px">
                          <For each={state.projects}>
                            {(p) => (
                              <span>
                                <i style={{ background: `var(--p${p.color})` }} />
                                {projectName(p.id)}
                              </span>
                            )}
                          </For>
                        </div>
                        <div class="chart">
                          <LoadChart report={rep()} />
                        </div>
                      </div>
                      <div class="card card-pad">
                        <div class="chart-head">
                          <b>{t("cap.hit")}</b>
                          <span class="num">{t("cap.avg_hit", { n: avgHit() })}</span>
                        </div>
                        <div class="chart">
                          <HitChart report={rep()} />
                        </div>
                      </div>
                    </div>
                  </div>

                  <div class="section">
                    <div class="label">{t("cap.top")}</div>
                    <div class="list tbl">
                      <table>
                        <thead>
                          <tr>
                            <th>{t("cap.th.session")}</th>
                            <th class="col-hide">{t("cap.th.account")}</th>
                            <th class="n">{t("cap.th.share")}</th>
                            <th class="n col-hide">{t("cap.th.duration")}</th>
                            <th class="n col-hide">{t("cap.th.cache")}</th>
                          </tr>
                        </thead>
                        <tbody>
                          <For each={rep().top}>
                            {(s) => (
                              <tr>
                                <td class="ttl">
                                  <a
                                    href={href(s.session ? `/session?s=${s.session}` : "/journal")}
                                    title={plainTitle(s.title)}
                                  >
                                    {plainTitle(s.title)}
                                  </a>
                                </td>
                                <td class="col-hide muted">
                                  {state.accounts.find((a) => a.id === s.account)?.name ?? s.account}
                                </td>
                                <td class="n">
                                  {s.share.kind === "percent" ? (
                                    `${s.share.pct} %`
                                  ) : (
                                    <Show
                                      when={
                                        state.accounts.find((a) => a.id === s.account)?.usage.kind !==
                                        "subscription"
                                      }
                                      fallback={<span class="muted">{t("cap.included")}</span>}
                                    >
                                      <span title={t("cap.billed")}>{money(s.share.cents)}</span>
                                    </Show>
                                  )}
                                </td>
                                <td class="n col-hide">{duration(s.secs)}</td>
                                <td class="n col-hide">{s.cache_pct} %</td>
                              </tr>
                            )}
                          </For>
                        </tbody>
                      </table>
                    </div>
                  </div>
                </details>
              </>
            )}
          </Show>
        </Show>
      </div>
    </main>
  );
}

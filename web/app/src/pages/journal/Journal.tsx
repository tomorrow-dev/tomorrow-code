import { createEffect, createMemo, createSignal, For, on, Show } from "solid-js";
import { saved } from "../../activity/store";
import { ask, asksYou, isEmpty, state } from "../../data";
import { decisionTitle, dueIn, firstSentence, queue } from "../../decisions";
import { clock, dayClock, duration, longDay, plainDate, plainTitle, projectName } from "../../format";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { Bilan } from "../../gen/Bilan";
import type { BilanPeriod } from "../../gen/BilanPeriod";
import type { Decision } from "../../gen/Decision";
import type { ExternalThread } from "../../gen/ExternalThread";
import type { History } from "../../gen/History";
import type { HistoryDay } from "../../gen/HistoryDay";
import type { HistoryItem } from "../../gen/HistoryItem";
import type { SessionState } from "../../gen/SessionState";
import type { Key } from "../../i18n";
import { locale, say, t } from "../../i18n";
import { createResource } from "../../resource";
import { Bold } from "../../rich";
import { href, navigate, param, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { inScope, scopedProject } from "../../shell/scope";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Empty } from "../../ui/Empty";
import { ErrorCard } from "../../ui/ErrorCard";
import { Mark } from "../../ui/Mark";
import { PageHeader } from "../../ui/PageHeader";
import { Skeleton } from "../../ui/Skeleton";
import { backlogStamp, readColumn } from "../backlog/backlog";
import { EmptyBig } from "../shared/EmptyBig";
import { setOpenDecision } from "../view/openDecision";
import "./journal.css";
import { getJson, http } from "../../net";

const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};
const PERIODS: BilanPeriod[] = ["day", "week", "month"];
/** The deliveries of the week under which the pace says nothing yet. */
const PACE_MIN = 3;
/** The decisions that wait for you shown at the head of the week. */
const NEXT_MAX = 3;
const STUCK_ST = { failed: "bad", drift: "pause", waiting: "att" } as const;

/** The review of `period`, of the project or group `p` in view alone when given. */
const loadBilan = (q: { period: BilanPeriod; p: string }): Promise<Bilan> =>
  getJson(`/api/bilan?period=${q.period}${q.p ? `&p=${encodeURIComponent(q.p)}` : ""}`);

async function loadExternal(key: string): Promise<ExternalThread | null> {
  if (!key) return null;
  const res = await http(`/api/external?${new URLSearchParams({ key })}`);
  return res.ok ? ((await res.json()) as ExternalThread) : null;
}

/** « Reprendre dans tmrw »: a new session of the project, from a recap or whole. */
async function adopt(key: string, full: boolean) {
  const reply = await ask({ cmd: "adopt_external", key, full });
  if (reply?.reply === "started") navigate(`/session?s=${reply.session}`);
  else if (reply) toast(t("journal.ext.failed"), { error: true });
}

/** The thread of a session of another tool, read-only. */
function ExternalView(props: { id: string; onClose: () => void }) {
  const [thread] = createResource(() => props.id, loadExternal);
  const files = () => [...new Set((thread()?.turns ?? []).flatMap((turn) => turn.files))];
  return (
    <Show when={thread()}>
      {(th) => (
        <div class="card ext-thread">
          <div class="ext-head">
            <span class="tag">{t("journal.ext.readonly", { source: th().source })}</span>
            <b>{plainTitle(th().title)}</b>
            <span class="sp" />
            <button class="btn sm primary" type="button" onClick={() => adopt(th().key, false)}>
              {t("journal.ext.take")}
            </button>
            <Show when={th().key.startsWith("claude-code:")}>
              <button class="btn sm" type="button" onClick={() => adopt(th().key, true)}>
                {t("journal.ext.full")}
              </button>
            </Show>
            <button class="btn sm" type="button" onClick={() => props.onClose()}>
              {t("journal.ext.close")}
            </button>
          </div>
          <Show when={files().length > 0}>
            <div class="label">{t("journal.ext.files")}</div>
            <div class="mono ext-files">{files().join("  ")}</div>
          </Show>
          <For each={th().turns}>
            {(turn) => (
              <div class={turn.assistant ? "ext-turn agent" : "ext-turn you"}>
                <small>{turn.assistant ? t("journal.ext.agent") : t("journal.ext.you")}</small>
                <p>{turn.text}</p>
              </div>
            )}
          </For>
        </div>
      )}
    </Show>
  );
}

async function loadHistory(p: {
  q: string;
  state: string;
  repo: string;
  source: string;
  after?: string;
}): Promise<History> {
  return getJson(`/api/history?${new URLSearchParams(p)}`);
}

/** The head of « this week »: in progress and to check, the nearest milestone. */
interface WeekHead {
  doing: number;
  test: number;
  milestone: BacklogMilestone | undefined;
}

async function loadWeekHead(scope: { p: string; v: number }): Promise<WeekHead | null> {
  const open = await readColumn(scope.p, "doing");
  if (!open) return null;
  const mine = open.items.filter((i) => inScope(i.project));
  return {
    doing: mine.filter((i) => i.status === "doing").length,
    test: mine.filter((i) => i.status === "test").length,
    milestone: open.milestones
      .filter((m) => inScope(m.project) && m.total > 0 && m.done < m.total)
      .sort((a, b) => (a.due ?? "9999").localeCompare(b.due ?? "9999"))[0],
  };
}

/** When the nearest milestone ends at the pace of the week (what its project delivered), in one honest sentence. */
function forecast(w: WeekHead, b: Bilan): string | null {
  const m = w.milestone;
  if (!m) return null;
  const pace = b.projects.find((p) => p.project === m.project)?.ok ?? 0;
  if (pace < PACE_MIN) return t("journal.w.too_few", { title: m.title });
  const perDay = pace / Math.max(1, (b.to - b.from) / 86400);
  return t("journal.w.forecast", {
    title: m.title,
    date: plainDate(b.to + ((m.total - m.done) / perDay) * 86400),
  });
}

/** What follows from a decision: the recommendation that applies alone, a refusal, else why it is asked. */
const consequence = (d: Decision): string => {
  const n = dueIn(d);
  if (n !== null) return t("journal.w.due", { n });
  if (d.if_no) return t("decide.if_no", { text: say(d.if_no) });
  return firstSentence(say(d.why ?? d.context));
};

function WeekHeadView(props: { bilan: Bilan }) {
  const [head] = createResource(() => ({ p: scopedProject(), v: backlogStamp() }), loadWeekHead);
  const next = () =>
    queue()
      .filter((d) => asksYou(d) && inScope(d.project))
      .slice(0, NEXT_MAX);
  return (
    <div class="b-week">
      <Show when={head()}>
        {(w) => (
          <>
            <div class="b-wk-n">
              <span>
                <b class="ok">{props.bilan.shipped}</b> {t("journal.w.done")}
              </span>
              <span>
                <b>{w().doing}</b> {t("journal.w.doing")}
              </span>
              <a href={href("/work")}>
                <b>{w().test}</b> {t("journal.w.test")}
              </a>
            </div>
            <Show when={forecast(w(), props.bilan)}>{(f) => <p class="b-say">{f()}</p>}</Show>
          </>
        )}
      </Show>
      <div class="b-sec">
        <div class="label">{t("journal.w.next")}</div>
        <div class="list">
          <For each={next()} fallback={<div class="b-row muted">{t("journal.w.none")}</div>}>
            {(d) => (
              <a class="b-row" href={href("/")} onClick={() => setOpenDecision(d.id)}>
                <span class="st att" />
                <span>
                  <b class="strong" style="font-weight:500">
                    {decisionTitle(d)}
                  </b>
                  <small>{consequence(d)}</small>
                </span>
                <span class="num">{d.project ? projectName(d.project) : ""}</span>
              </a>
            )}
          </For>
        </div>
      </div>
    </div>
  );
}

const delta = (a: number, b: number) => (b ? Math.round(((a - b) / b) * 100) : 0);
/** The lines of a list of the review before « Show all ». */
const LISTED = 10;
const hours = (secs: number) => (secs >= 36000 ? `${Math.round(secs / 3600)} h` : duration(secs));
/** The gap of the cost to its estimate, signed, in percent. */
const gap = (cost: number, estimate: number) => {
  const d = delta(cost, estimate);
  return `${d > 0 ? "+" : ""}${d} %`;
};
const money = (cents: number) =>
  `${new Intl.NumberFormat(locale(), { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(cents / 100)} $`;

function BilanView() {
  const asked = param("period") as BilanPeriod | null;
  const [period, setPeriod] = createSignal<BilanPeriod>(asked && PERIODS.includes(asked) ? asked : "week");
  const [bilan, { refetch }] = createResource(() => ({ period: period(), p: project() }), loadBilan);
  const [md, setMd] = createSignal<string | null>(null);
  const [all, setAll] = createSignal(false);
  const label = (b: Bilan) =>
    b.period === "day"
      ? longDay(b.to)
      : b.period === "week"
        ? `${plainDate(b.from)} → ${plainDate(b.to)}`
        : new Intl.DateTimeFormat(locale(), { month: "long" }).format(b.to * 1000);
  const kpis = (b: Bilan) =>
    [
      {
        k: t("journal.k.shipped"),
        v: String(b.shipped),
        d: delta(b.shipped, b.shipped_prev),
        prev: b.shipped_prev,
        upGood: true,
      },
      {
        k: t("journal.k.agent"),
        v: hours(b.agent_secs),
        d: delta(b.agent_secs, b.agent_secs_prev),
        prev: b.agent_secs_prev,
        upGood: true,
      },
      {
        k: t("journal.k.human"),
        v: hours(b.human_secs),
        d: -Math.abs(delta(b.human_secs, b.human_secs_prev)),
        prev: b.human_secs_prev,
        upGood: false,
      },
      {
        k: t("journal.k.capacity"),
        v: `${b.capacity_pct} %`,
        d: delta(b.capacity_pct, b.capacity_pct_prev),
        prev: b.capacity_pct_prev,
        upGood: null,
      },
    ].map((x) => ({ ...x, cls: x.upGood === null || !x.d ? "flat" : x.d > 0 === x.upGood ? "up" : "down" }));
  const markdown = (b: Bilan) =>
    `# ${t("journal.md.title", { range: label(b) })}\n\n- ${t("journal.k.shipped")} : ${b.shipped} (${b.shipped_prev})\n- ${t("journal.k.agent")} : ${hours(b.agent_secs)}\n- ${t("journal.k.human")} : ${hours(b.human_secs)}\n- ${t("journal.k.capacity")} : ${b.capacity_pct} %\n- ${t("journal.md.fixed", { n: b.fixed, total: b.fixed + b.failures })}\n\n## ${t("journal.shipped")}\n\n${b.delivered.map((d) => `- ${d.title} (${d.detail})`).join("\n")}\n\n## ${t("journal.stuck")}\n\n${b.stuck.map((s) => `- ${s.title}`).join("\n")}\n`;

  return (
    <section>
      <div class="b-top">
        <div class="seg sm" role="group" aria-label={t("journal.period")}>
          <For each={PERIODS}>
            {(p) => (
              <button
                type="button"
                aria-pressed={period() === p}
                onClick={() => {
                  setPeriod(p);
                  setAll(false);
                }}
              >
                {t(`journal.p.${p}` as Key)}
              </button>
            )}
          </For>
        </div>
        <span class="muted" style="font-size:var(--fs-sm)">
          {bilan() ? t("journal.compared", { range: label(bilan() as Bilan) }) : ""}
        </span>
        <span class="sp" />
        <button
          class="btn sm"
          type="button"
          disabled={!bilan()}
          onClick={() => {
            const b = bilan();
            if (!b) return;
            const text = markdown(b);
            void navigator.clipboard?.writeText(text).catch(() => {});
            setMd(text);
          }}
        >
          {t("journal.export")}
        </button>
      </div>
      <Show when={bilan.loading && !bilan()}>
        <div aria-busy="true">
          <For each={[0, 1, 2]}>{() => <Skeleton height="64px" />}</For>
        </div>
      </Show>
      <Show when={bilan.error}>
        <ErrorCard what={t("journal.what_bilan")} retry={() => void refetch()} />
      </Show>
      <Show when={bilan()}>
        {(b) => (
          <>
            <Show when={b().period === "week"}>
              <WeekHeadView bilan={b()} />
            </Show>
            <p class="b-say">
              <b class="ok">{t("journal.say.shipped", { n: b().shipped })}</b>{" "}
              {t("journal.say.before", { n: b().shipped_prev })}, {t("journal.say.for")}{" "}
              <b>{hours(b().human_secs)}</b> {t("journal.say.of_you")}.{" "}
              <Bold text={t("journal.say.fixed", { n: b().fixed, total: b().fixed + b().failures })} />{" "}
              <Show when={b().drift}>{(d) => <Bold text={d()} class="warn" />}</Show>
            </p>
            <div class="b-kpis">
              <For each={kpis(b())}>
                {(k) => (
                  <div class="b-kpi">
                    <span class="k">{k.k}</span>
                    <b>{k.v}</b>
                    {/* Nothing to compare with: no percentage. */}
                    <Show when={k.prev > 0}>
                      <span class={`d ${k.cls}`}>
                        {k.d > 0 ? "+" : ""}
                        {k.d} %
                      </span>
                    </Show>
                  </div>
                )}
              </For>
            </div>
            <Show when={state.projects.length > 1}>
              <div class="b-sec">
                <div class="label">{t("journal.by_project")}</div>
                <div class="list">
                  <For each={b().projects.filter((p) => inScope(p.project))}>
                    {(p) => (
                      <div class="b-pj">
                        <span class="nm">
                          <span
                            class={`pdot p${state.projects.find((x) => x.id === p.project)?.color ?? 0}`}
                          />
                          {projectName(p.project)}
                        </span>
                        <span class="sq" title={t("journal.sq", { ok: p.ok, bad: p.bad, open: p.open })}>
                          <For each={Array.from({ length: p.ok })}>{() => <i />}</For>
                          <For each={Array.from({ length: p.bad })}>{() => <i class="bad" />}</For>
                          <For each={Array.from({ length: p.open })}>{() => <i class="open" />}</For>
                        </span>
                        <small class="muted">{p.note}</small>
                      </div>
                    )}
                  </For>
                </div>
              </div>
            </Show>
            <div class="b-sec">
              <div class="label">{t("journal.shipped")}</div>
              <div class="list">
                <For each={all() ? b().delivered : b().delivered.slice(0, LISTED)}>
                  {(d) => (
                    <a
                      class="b-row"
                      href={
                        d.item ? href(`/work?item=${d.item}`, d.project ?? undefined) : href("/pull-requests")
                      }
                      style="color:inherit;text-decoration:none"
                    >
                      <span class="st ok" />
                      <span>
                        <b class="strong" style="font-weight:500">
                          {d.title}
                        </b>
                        <small>{d.detail}</small>
                      </span>
                      <span class="num">
                        {new Intl.DateTimeFormat(locale(), { weekday: "short" }).format(d.at * 1000)}
                      </span>
                    </a>
                  )}
                </For>
              </div>
            </div>
            <div class="b-sec">
              <div class="label">{t("journal.stuck")}</div>
              <div class="list">
                <For each={all() ? b().stuck : b().stuck.slice(0, LISTED)}>
                  {(s) => {
                    const row = (
                      <>
                        <span class={`st ${STUCK_ST[s.kind]}`} />
                        <span>
                          <b class="strong" style="font-weight:500">
                            {plainTitle(s.title)}
                          </b>
                          <small>{s.detail}</small>
                        </span>
                        <span />
                      </>
                    );
                    return (
                      <Show when={s.item} fallback={<div class="b-row">{row}</div>}>
                        {(id) => (
                          <a class="b-row" href={href(`/work?item=${id()}`, s.project ?? undefined)}>
                            {row}
                          </a>
                        )}
                      </Show>
                    );
                  }}
                </For>
              </div>
            </div>
            <Show when={!all() && Math.max(b().delivered.length, b().stuck.length) > LISTED}>
              <button class="btn sm ghost" type="button" onClick={() => setAll(true)}>
                {t("journal.all", { n: b().delivered.length + b().stuck.length })}
              </button>
            </Show>
          </>
        )}
      </Show>
      <Show when={md()}>
        {(text) => (
          <div class="scrim" onClick={(e) => e.target === e.currentTarget && setMd(null)}>
            <div class="palette" style="padding:14px" role="dialog" aria-label={t("journal.md.aria")}>
              <div style="display:flex;align-items:center;margin-bottom:10px">
                <b class="strong">{t("journal.md.head")}</b>
                <span class="muted" style="margin-left:8px;font-size:var(--fs-xs)">
                  {t("journal.md.copied")}
                </span>
                <span style="flex:1" />
                <button class="btn ghost icon sm" type="button" onClick={() => setMd(null)}>
                  <Icon name="x" />
                </button>
              </div>
              <pre class="code md-prev">{text()}</pre>
              <div style="display:flex;gap:8px;margin-top:10px">
                <button class="btn sm" type="button" onClick={() => setMd(null)}>
                  {t("queue.close")}
                </button>
                <span style="flex:1" />
                <button
                  class="btn primary sm"
                  type="button"
                  onClick={() => {
                    setMd(null);
                    toast(t("journal.md.sent"));
                  }}
                >
                  {t("journal.md.ntfy")}
                </button>
              </div>
            </div>
          </div>
        )}
      </Show>
    </section>
  );
}

function SessionsView() {
  const [q, setQ] = createSignal("");
  const [st, setSt] = createSignal("");
  const [mine, setMine] = createSignal(false);
  const [repo, setRepo] = createSignal(project());
  const [source, setSource] = createSignal("");
  const [open, setOpen] = createSignal("");
  const filters = () => ({ q: q().trim(), state: st(), repo: repo(), source: source() });
  const [history, { refetch }] = createResource(filters, loadHistory);
  /** The pages read after the first one, by « Show more ». */
  const [pages, setPages] = createSignal<History[]>([]);
  const [paging, setPaging] = createSignal(false);
  let asked = 0;
  createEffect(
    on(history, () => {
      asked++;
      setPages([]);
      setPaging(false);
    }),
  );
  const next = () => (pages().at(-1) ?? history())?.next ?? null;
  const showMore = async () => {
    const after = next();
    if (!after || paging()) return;
    const n = ++asked;
    setPaging(true);
    const page = await loadHistory({ ...filters(), after }).catch(() => null);
    if (n !== asked) return;
    setPaging(false);
    if (page) setPages([...pages(), page]);
    else toast(t("journal.more_failed"), { error: true });
  };
  /** The days of every page read, a day cut by a page joined back. */
  const days = createMemo(() =>
    [history(), ...pages()]
      .flatMap((page) => page?.days ?? [])
      .reduce<HistoryDay[]>((all, d) => {
        const last = all.at(-1);
        if (last?.day === d.day) all[all.length - 1] = { day: d.day, items: [...last.items, ...d.items] };
        else all.push(d);
        return all;
      }, []),
  );
  const label = (ts: number) => {
    const d = new Date(ts * 1000);
    const today = new Date();
    const diff = Math.round(
      (new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime() -
        new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()) /
        86400000,
    );
    return diff === 0 ? t("journal.today") : diff === 1 ? t("journal.yesterday") : longDay(ts);
  };
  const FILTERS: [string, Key][] = [
    ["", "journal.f.all"],
    ["waiting", "journal.f.waiting"],
    ["done", "journal.f.done"],
    ["failed", "journal.f.failed"],
  ];
  const SOURCES: [string, Key][] = [
    ["", "journal.s.all"],
    ["tmrw", "journal.s.tmrw"],
    ["claude-code", "journal.s.claude"],
    ["opencode", "journal.s.opencode"],
  ];
  /** The actions of an entry of the journal (ADR 0024): open it, copy it, narrow the list to its project, state or
   * source. */
  const itemActs = defineActions("journal", (it: HistoryItem): Act[] => [
    {
      id: "open",
      label: t("journal.a.open"),
      icon: "right",
      keys: "Enter",
      run: () => (it.source ? setOpen(it.id) : navigate(`/session?s=${it.id}`)),
    },
    {
      id: "copy",
      label: t("journal.a.copy"),
      icon: "clip",
      run: () =>
        void navigator.clipboard
          ?.writeText(`${said(it)} · ${projectName(it.project)} · ${clock(it.at)}`)
          .then(() => toast(t("journal.a.copied"))),
    },
    { id: "repo", label: t("journal.a.repo"), icon: "folder", run: () => setRepo(it.project) },
    ...(FILTERS.some(([v]) => v === it.state)
      ? [{ id: "state", label: t("journal.a.state"), icon: "target" as const, run: () => setSt(it.state) }]
      : []),
    ...(it.source
      ? [
          {
            id: "source",
            label: t("journal.a.source"),
            icon: "ext" as const,
            run: () => setSource(it.source ?? ""),
          },
        ]
      : []),
  ]);
  const itemMenu = useActionMenu<HistoryItem>(itemActs);
  const h = () => history();
  /** What happened, as one sentence. */
  const said = (it: HistoryItem) =>
    t(
      (
        {
          done: "journal.s_done",
          failed: "journal.s_failed",
          waiting: "journal.s_waiting",
          paused: "journal.s_paused",
        } as Record<string, Key>
      )[it.state] ?? "journal.s_started",
      { title: plainTitle(it.title) },
    );
  return (
    <section>
      <Show when={itemMenu.menu()}>
        {(m) => <ActionMenu at={m()} acts={itemActs(m().of)} close={itemMenu.close} />}
      </Show>
      <div class="searchbar">
        <Icon name="search" />
        <input
          name="search"
          class="input"
          type="search"
          placeholder={t("journal.search_ph")}
          aria-label={t("journal.search")}
          value={q()}
          onInput={(e) => setQ(e.currentTarget.value)}
        />
      </div>
      <div class="filters">
        <div class="chips" role="group" aria-label={t("journal.state")}>
          <For each={FILTERS}>
            {([v, key]) => (
              <button class="chip" type="button" aria-pressed={st() === v} onClick={() => setSt(v)}>
                {t(key)}
              </button>
            )}
          </For>
          <button class="chip" type="button" aria-pressed={mine()} onClick={() => setMine(!mine())}>
            {t("act.mine")}
          </button>
        </div>
      </div>
      <Show when={mine()}>
        <div class="list">
          <For
            each={[...saved()].reverse()}
            fallback={
              <div class="card empty">
                <b>{t("act.none")}</b>
              </div>
            }
          >
            {(a) => (
              <div class="item">
                <span class={`st ${a.state === "refused" ? "bad" : a.state === "done" ? "ok" : "idle"}`} />
                <span class="t">
                  <b>{a.label}</b>
                  <small>
                    {t(`act.${a.state}` as const)}
                    {a.reason ? ` : ${a.reason}` : ""}
                  </small>
                </span>
                <span class="meta">
                  <span class="num">{dayClock(Math.floor(a.at / 1000))}</span>
                </span>
              </div>
            )}
          </For>
        </div>
      </Show>
      <details class="jr-more" hidden={mine()}>
        <summary>{t("journal.more")}</summary>
        <div class="filters">
          <select
            name="repo"
            class="select"
            aria-label={t("journal.repo")}
            value={repo()}
            onChange={(e) => setRepo(e.currentTarget.value)}
          >
            <option value="">{t("journal.all_repos")}</option>
            <For each={state.projects}>{(p) => <option value={p.id}>{p.id}</option>}</For>
          </select>
          <select
            name="source"
            class="select"
            aria-label={t("journal.source")}
            value={source()}
            onChange={(e) => setSource(e.currentTarget.value)}
          >
            <For each={SOURCES}>{([v, key]) => <option value={v}>{t(key)}</option>}</For>
          </select>
        </div>
      </details>
      <Show when={open()}>
        <ExternalView id={open()} onClose={() => setOpen("")} />
      </Show>
      <Show when={!mine() && (h()?.hits.length ?? 0) > 0}>
        <div>
          <div class="label">
            {t("journal.in_journal")} <span class="n">{h()?.hits.length}</span>
          </div>
          <div class="list">
            <For each={h()?.hits}>
              {(hit) => (
                <a class="hit" href={href(`/session?s=${hit.session}`)}>
                  <span class="where">
                    <span class="tag">{t(hit.kind === "reply" ? "hit.reply" : "hit.prompt")}</span>
                    <span class="strong">{hit.title || hit.session}</span>
                    <span>{t("hit.turn", { n: hit.turn })}</span>
                    <span>{dayClock(hit.at)}</span>
                  </span>
                  <span class="snip">
                    <Mark text={hit.text} needle={q()} />
                  </span>
                </a>
              )}
            </For>
          </div>
          <div style="height:24px" />
        </div>
      </Show>
      <div hidden={mine()}>
        <For
          each={days()}
          fallback={
            <>
              <Show when={history.error}>
                <ErrorCard what={t("journal.what_history")} retry={() => void refetch()} />
              </Show>
              <Show when={!history.loading && !history.error}>
                <Show
                  when={q().trim() || st() || repo() || source()}
                  fallback={<Empty icon="history" text={t("journal.none_hint")} />}
                >
                  <Empty
                    icon="search"
                    text={
                      q().trim()
                        ? t("journal.no_match", { query: q().trim() })
                        : t("journal.no_match_filters")
                    }
                    action={{
                      label: t("journal.clear"),
                      run: () => {
                        setQ("");
                        setSt("");
                        setRepo("");
                        setSource("");
                      },
                    }}
                  />
                </Show>
              </Show>
            </>
          }
        >
          {(d, i) => (
            <>
              <div class="label" style={{ "margin-top": i() === 0 ? "0" : "20px" }}>
                {label(d.day)} <span class="n">{d.items.length}</span>
              </div>
              <div class="list">
                <For each={d.items}>
                  {(it) => (
                    <a
                      class="item"
                      href={href(`/session?s=${it.id}`)}
                      {...itemMenu.on(it)}
                      onClick={(e) => {
                        if (!it.source) return;
                        e.preventDefault();
                        setOpen(it.id);
                      }}
                    >
                      <span class={`st ${ST[it.state]}`} />
                      <span class="t">
                        <b class="jr-said">
                          <Mark text={said(it)} needle={q()} />
                        </b>
                        <small>{projectName(it.project)}</small>
                      </span>
                      <span class="meta">
                        <Show when={it.source}>{(src) => <span class="tag">{src()}</span>}</Show>
                        <span class="num">{clock(it.at)}</span>
                        <Show when={it.state === "paused"}>
                          <button
                            class="btn sm"
                            type="button"
                            onClick={(e) => {
                              e.preventDefault();
                              toast(t("journal.resumed"), { ms: 1500 });
                              setTimeout(() => navigate(`/session?s=${it.id}`), 900);
                            }}
                          >
                            {t("journal.resume")}
                          </button>
                        </Show>
                      </span>
                    </a>
                  )}
                </For>
              </div>
            </>
          )}
        </For>
        <Show when={next()}>
          <button
            type="button"
            class="btn sm ghost jr-show-more"
            disabled={paging()}
            onClick={() => void showMore()}
          >
            {t("journal.show_more")}
          </button>
        </Show>
      </div>
    </section>
  );
}

export default function Journal() {
  const [tab, setTab] = createSignal<"bilan" | "sessions">(param("view") === "bilan" ? "bilan" : "sessions");
  const sessionsSeen = createMemo(() => tab() === "sessions");
  return (
    <main class="page ui-page pg-journal">
      <PageHeader
        title={t("nav.journal")}
        bar={
          <Show when={!isEmpty()}>
            <div class="seg" role="group" aria-label={t("journal.view")}>
              <button type="button" aria-pressed={tab() === "sessions"} onClick={() => setTab("sessions")}>
                {t("journal.tab.sessions")}
              </button>
              <button type="button" aria-pressed={tab() === "bilan"} onClick={() => setTab("bilan")}>
                {t("journal.tab.bilan")}
              </button>
            </div>
          </Show>
        }
      />
      <div class="ui-scroll">
        <div class="jr-body">
          <Show
            when={!isEmpty()}
            fallback={
              <>
                <EmptyBig
                  title={t("empty.journal")}
                  text={t("empty.journal_d")}
                  actions={[{ label: t("empty.journal_act"), run: () => navigate("/new") }]}
                />
              </>
            }
          >
            <Show when={tab() === "bilan"}>
              <BilanView />
            </Show>
            <Show when={sessionsSeen()}>
              <SessionsView />
            </Show>
          </Show>
        </div>
      </div>
    </main>
  );
}

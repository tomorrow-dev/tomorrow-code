import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";
import { state } from "../../data";
import { useItems } from "../../doing/items";
import { sessionTitle } from "../../doing/rules";
import { fullDate, projectName, when } from "../../format";
import type { Session } from "../../gen/Session";
import type { SessionState } from "../../gen/SessionState";
import type { Key } from "../../i18n";
import { t } from "../../i18n";
import { href, navigate, param } from "../../router";
import { Icon } from "../../shell/Icon";
import { inScope } from "../../shell/scope";
import { ErrorCard } from "../../ui/ErrorCard";
import { PageHeader } from "../../ui/PageHeader";
import { Row } from "../../ui/Row";
import { RoutineList } from "../shared/Routines";
import { slotState } from "./slots";
import "./sessions.css";

const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};

/** The views of the list: what runs, what waits for the person, what is over. */
type View = "running" | "mine" | "done";
const VIEWS: { id: View; label: Key; has: (s: Session) => boolean }[] = [
  {
    id: "running",
    label: "sessions.f.running",
    has: (s) => s.state === "working" || s.state === "queued" || s.running.length > 0,
  },
  { id: "mine", label: "sessions.f.mine", has: (s) => s.state === "waiting" || s.state === "failed" },
  { id: "done", label: "sessions.f.done", has: (s) => s.state === "done" },
];
/** Rows built at first, then as many more each time the end of the list nears. */
const PAGE = 30;

/** When the session last moved: its end, its last step, its start. */
const last = (s: Session) => s.ended_at ?? s.doing?.at ?? s.started_at;

/** Changes one parameter of the address, without a new entry in the history. */
function setParam(name: string, value: string | null): void {
  const u = new URL(location.href);
  if (value) u.searchParams.set(name, value);
  else u.searchParams.delete(name);
  navigate(u.pathname + u.search, { replace: true });
}

/** The places taken, in the bar; the cards per project and host open under it. */
function Places() {
  const projects = () => state.projects.filter((p) => inScope(p.id));
  const host = () => state.hosts[0];
  const runs = () => state.sessions.filter((s) => s.state === "working").length;
  const cap = () => host()?.slots ?? projects().reduce((n, p) => n + p.slots, 0);
  const full = () =>
    projects().some((p) =>
      ["full", "over"].includes(
        slotState(state.sessions.filter((s) => s.project === p.id && s.state === "working").length, p.slots),
      ),
    );
  return (
    <details class="places-line">
      <summary classList={{ warn: full() }}>{t("sessions.places_line", { n: runs(), cap: cap() })}</summary>
      <div class="places">
        <For each={projects()}>
          {(p) => {
            const used = () =>
              state.sessions.filter((s) => s.project === p.id && s.state === "working").length;
            const u = () => Math.min(used(), p.slots);
            const st = () => slotState(used(), p.slots);
            return (
              <div class="pl">
                <b>
                  <span class={`pdot p${p.color}`} />
                  {projectName(p.id)}
                </b>
                <Show
                  when={st() !== "uncapped"}
                  fallback={<span class="num">{t("sessions.uncapped", { n: used() })}</span>}
                >
                  <span class="num" classList={{ full: st() === "full" || st() === "over" }}>
                    {t("sessions.places", { u: u(), cap: p.slots })}
                    <Show when={st() === "over"}> · +{used() - p.slots}</Show>
                  </span>
                  <span class="slots">
                    <For each={Array.from({ length: p.slots })}>
                      {(_, i) => <i classList={{ on: i() < u() }} />}
                    </For>
                  </span>
                </Show>
                <a href={href("/settings")}>
                  {st() === "over"
                    ? t("sessions.over", { n: used() - p.slots })
                    : st() === "full"
                      ? t("sessions.full")
                      : t("sessions.tune")}
                </a>
              </div>
            );
          }}
        </For>
        <Show when={host()}>
          {(h) => (
            <div class="pl">
              <b>
                <Icon name="server" />
                {h().name}
              </b>
              <span class="num">{t("sessions.total", { n: runs(), cap: h().slots })}</span>
              <span class="slots">
                <For each={Array.from({ length: h().slots })}>
                  {(_, i) => <i classList={{ on: i() < runs() }} />}
                </For>
              </span>
              <a href={href("/system")}>{t("sessions.cpu", { n: h().cpu_pct })}</a>
            </div>
          )}
        </Show>
      </div>
    </details>
  );
}

function Line(props: { s: Session; title: string }) {
  const s = () => props.s;
  const p = () => state.projects.find((x) => x.id === s().project);
  return (
    <Row
      title={props.title}
      status={<span class={`st ${ST[s().state]}`} />}
      project={
        <>
          <span class={`pdot p${p()?.color ?? 0}`} />
          {projectName(s().project)}
        </>
      }
      meta={<span title={last(s()) ? fullDate(last(s())) : undefined}>{when(last(s()))}</span>}
      href={href(`/session?s=${s().id}`)}
    />
  );
}

export default function Sessions() {
  const items = useItems();
  const view = (): View | "planned" | null => {
    const f = param("filter") ?? param("f");
    return f === "planned" || VIEWS.some((v) => v.id === f) ? (f as View | "planned") : null;
  };
  const [query, setQuery] = createSignal(param("q") ?? "");
  const [account, setAccount] = createSignal("");
  const scoped = createMemo(() => state.sessions.filter((s) => inScope(s.project)));
  const count = (v: View) => scoped().filter(VIEWS.find((x) => x.id === v)?.has ?? (() => false)).length;
  const title = (s: Session) => sessionTitle(s, items(), t("doing.untitled"));
  const list = createMemo(() => {
    const v = VIEWS.find((x) => x.id === view());
    const q = query().trim().toLowerCase();
    return scoped()
      .filter(
        (s) =>
          (!v || v.has(s)) &&
          (!account() || s.account === account()) &&
          (!q || `${title(s)} ${projectName(s.project)} ${s.branch}`.toLowerCase().includes(q)),
      )
      .sort((a, b) => Number(b.state === "waiting") - Number(a.state === "waiting") || last(b) - last(a));
  });

  const [shown, setShown] = createSignal(PAGE);
  let scroller: HTMLDivElement | undefined;
  let end: HTMLDivElement | undefined;
  createEffect(
    on([view, query, account], () => {
      setShown(PAGE);
      scroller?.scrollTo({ top: 0 });
    }),
  );
  onMount(() => {
    if (!end || typeof IntersectionObserver === "undefined") return setShown(Number.POSITIVE_INFINITY);
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && shown() < list().length) setShown(shown() + PAGE);
      },
      { root: scroller, rootMargin: "0px 0px 400px 0px" },
    );
    // Observed again once rows came in: the end may still be in reach, and only a change would say so.
    createEffect(
      on(shown, () => {
        if (!end) return;
        io.unobserve(end);
        io.observe(end);
      }),
    );
    onCleanup(() => io.disconnect());
  });

  const pick = (v: View | "planned" | null) => setParam("filter", v === view() ? null : v);

  return (
    <main class="page pg-sessions">
      <PageHeader
        title={t("nav.sessions")}
        count={scoped().length}
        action={
          <a class="btn primary sm" href={href("/new")}>
            {t("nav.new_session")}
          </a>
        }
        bar={
          <>
            <label class="ses-filter">
              <Icon name="search" />
              <input
                id="sessions-filter"
                name="q"
                type="search"
                placeholder={t("sessions.filter")}
                aria-label={t("sessions.filter_label")}
                value={query()}
                onInput={(e) => setQuery(e.currentTarget.value)}
                onChange={(e) => setParam("q", e.currentTarget.value.trim() || null)}
              />
            </label>
            <div class="seg" role="group" aria-label={t("sessions.state")}>
              <button type="button" aria-pressed={view() === null} onClick={() => pick(null)}>
                {t("sessions.f.all")}
              </button>
              <For each={VIEWS}>
                {(v) => (
                  <button type="button" aria-pressed={view() === v.id} onClick={() => pick(v.id)}>
                    {t(v.label)} <span class="n">{count(v.id)}</span>
                  </button>
                )}
              </For>
              <Show when={state.routines.length > 0}>
                <button type="button" aria-pressed={view() === "planned"} onClick={() => pick("planned")}>
                  {t("plan.filter")}
                </button>
              </Show>
            </div>
            <span class="grow" />
            <Show when={state.accounts.length > 1}>
              <select
                id="sessions-account"
                name="account"
                class="select"
                aria-label={t("sessions.account")}
                value={account()}
                onChange={(e) => setAccount(e.currentTarget.value)}
              >
                <option value="">{t("sessions.all_accounts")}</option>
                <For each={state.accounts}>{(a) => <option value={a.id}>{a.name}</option>}</For>
              </select>
            </Show>
            <Places />
          </>
        }
      />
      <Show when={items.failed()}>
        <ErrorCard what={t("doing.items_what")} retry={items.retry} />
      </Show>
      <div class="ses-list" ref={scroller}>
        <Show when={view() !== "planned"} fallback={<RoutineList />}>
          <For each={list().slice(0, shown())}>{(s) => <Line s={s} title={title(s)} />}</For>
          <Show when={list().length === 0}>
            <p class="ses-none">{t("sessions.no_match")}</p>
          </Show>
        </Show>
        <div ref={end} />
      </div>
    </main>
  );
}

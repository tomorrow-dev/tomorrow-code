import { createMemo, createSignal, For, Show } from "solid-js";
import { send, state } from "../../data";
import { what } from "../../doing/Agent";
import { useItems } from "../../doing/items";
import { sessionTitle } from "../../doing/rules";
import { duration, nowSecs, projectName } from "../../format";
import type { Command } from "../../gen/Command";
import type { Session } from "../../gen/Session";
import type { SessionState } from "../../gen/SessionState";
import type { Key } from "../../i18n";
import { say, t } from "../../i18n";
import { Lazy } from "../../lazy";
import { Code } from "../../rich";
import { href, navigate, param, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { inScope } from "../../shell/scope";
import { toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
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
/** Three groups, said in the words of a person: what runs (or waits), what is over, what failed. */
type Group = "run" | "done" | "failed";
const GROUPS: { id: Group; label: Key; states: SessionState[] }[] = [
  { id: "run", label: "doing.g.run", states: ["waiting", "working", "queued", "paused", "idle"] },
  { id: "failed", label: "doing.g.failed", states: ["failed"] },
  { id: "done", label: "doing.g.done", states: ["done"] },
];
const PAGE = 25;

/** One line under the list: the places taken; the cards per project and host open under it. */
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
                  {p.id}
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
                <a href={href("/reglages")}>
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
              <a href={href("/systeme")}>{t("sessions.cpu", { n: h().cpu_pct })}</a>
            </div>
          )}
        </Show>
      </div>
    </details>
  );
}

const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

function Row(props: { s: Session; index: number; items: { id: string; project: string; title: string }[] }) {
  const s = () => props.s;
  const title = () => sessionTitle(s(), props.items, t("doing.untitled"));
  const p = () => state.projects.find((x) => x.id === s().project);
  const why = () =>
    s().state === "paused" || s().state === "queued" ? "warn" : s().state === "failed" ? "bad" : "";
  const dur = () => (s().state === "queued" ? "—" : duration((s().ended_at ?? nowSecs()) - s().started_at));

  const act = (e: Event, kind: Command["cmd"], message: string, inverse?: Command) => {
    e.preventDefault();
    e.stopPropagation();
    void send({ cmd: kind, id: s().id } as Command);
    toast(message, { undo: inverse ? () => void send(inverse) : undefined });
  };
  const open = () => navigate(`/session?s=${s().id}`);

  return (
    <div
      class={`ses ${s().state === "waiting" ? "att" : ""}`}
      role="link"
      tabindex="0"
      data-id={s().id}
      onClick={(e) => !(e.target as HTMLElement).closest("a, button") && open()}
      onKeyDown={(e) => e.key === "Enter" && open()}
    >
      {s().state === "queued" ? (
        <span class="qpos">{props.index + 1}</span>
      ) : (
        <span class={`st ${ST[s().state]}`} />
      )}
      <span class="tx">
        <b title={title()}>
          <Code text={title()} />
        </b>
        <small>
          <Show when={p()}>{(x) => <span class={`pdot p${x().color}`} />}</Show>
          <span class={`why ${why()}`}>
            {s().status && (s().state === "failed" || s().state === "waiting")
              ? say(s().status)
              : sentence(what(s(), nowSecs()))}
          </span>
          {project() ? "" : ` · ${projectName(s().project)}`}
          <Show when={s().branch}>{` · ${s().branch}`}</Show>
          <Show when={["paused", "failed", "waiting"].includes(s().state)}>{` · ${dur()}`}</Show>
        </small>
      </span>
      <span class="sa">
        <Show when={s().state === "working"}>
          <button
            class="btn sm ghost"
            type="button"
            onClick={(e) =>
              act(e, "pause_session", t("sessions.m.pause", { title: s().title }), {
                cmd: "resume_session",
                id: s().id,
              })
            }
          >
            {t("sessions.a.pause")}
          </button>
          <a class="btn sm ghost" href={href("/code", s().project)}>
            {t("sessions.a.terminal")}
          </a>
        </Show>
        <Show when={s().state === "queued"}>
          <button
            class="btn sm ghost"
            type="button"
            title={t("sessions.a.up_title")}
            onClick={(e) => act(e, "move_up", t("sessions.m.up", { title: s().title }))}
          >
            ↑
          </button>
          <button
            class="btn sm ghost"
            type="button"
            onClick={(e) =>
              act(e, "start_now", t("sessions.m.now", { title: s().title }), {
                cmd: "pause_session",
                id: s().id,
              })
            }
          >
            {t("sessions.a.now")}
          </button>
        </Show>
      </span>
      <span class="end">
        <Show when={!["paused", "failed", "waiting"].includes(s().state)}>
          <span class="num">{dur()}</span>
        </Show>
        <Show when={s().state === "paused"}>
          <button
            class="btn sm"
            type="button"
            onClick={(e) =>
              act(e, "resume_session", t("sessions.m.resume", { title: s().title }), {
                cmd: "pause_session",
                id: s().id,
              })
            }
          >
            {t("sessions.a.resume")}
          </button>
        </Show>
        <Show when={s().state === "failed"}>
          <button
            class="btn sm"
            type="button"
            onClick={(e) =>
              act(e, "retry", t("sessions.m.retry", { title: s().title }), {
                cmd: "pause_session",
                id: s().id,
              })
            }
          >
            {t("sessions.a.retry")}
          </button>
        </Show>
        <Show when={s().state === "waiting"}>
          <a class="btn sm primary" href={href("/")}>
            {t("sessions.a.decide")}
          </a>
        </Show>
      </span>
    </div>
  );
}

export default function Sessions() {
  const items = useItems();
  const [filter, setFilter] = createSignal<Group | "all" | "planned">(
    param("f") === "planned" ? "planned" : "all",
  );
  const [account, setAccount] = createSignal("");
  const goal = () => state.objectives.find((o) => o.id === param("o"));
  const scoped = createMemo(() =>
    state.sessions.filter((s) => inScope(s.project) && (!param("o") || s.objective === param("o"))),
  );
  const inGroup = (g: Group, st: SessionState) =>
    GROUPS.find((x) => x.id === g)?.states.includes(st) ?? false;
  const count = (g: Group) => scoped().filter((s) => inGroup(g, s.state)).length;
  const list = createMemo(() =>
    scoped().filter(
      (s) =>
        (filter() === "all" || inGroup(filter() as Group, s.state)) &&
        (!account() || s.account === account()),
    ),
  );

  return (
    <main class="page pg-sessions">
      <header class="page-head">
        <div>
          <h1>{t("nav.sessions")}</h1>
        </div>
        <div class="actions">
          <a class="btn primary" href={href("/nouvelle")}>
            {t("nav.new_session")}
          </a>
        </div>
      </header>

      <Show when={items.failed()}>
        <ErrorCard what={t("doing.items_what")} retry={items.retry} />
      </Show>
      <Show when={goal()}>
        {(g) => (
          <p class="muted" style="margin:0 0 12px">
            <span class="chip" style="cursor:default">
              {t("sessions.goal_filter", { name: g().name.split(" :")[0] ?? g().name })}
            </span>{" "}
            <a class="lnk" href={href("/sessions")}>
              {t("sessions.clear_filter")}
            </a>
          </p>
        )}
      </Show>
      <div class="bar-f">
        <div class="chips" role="group" aria-label={t("sessions.state")}>
          <button
            class="chip"
            type="button"
            aria-pressed={filter() === "all"}
            onClick={() => setFilter("all")}
          >
            {t("sessions.all")}
          </button>
          <For each={GROUPS.filter((g) => count(g.id) > 0)}>
            {(g) => (
              <button
                class="chip"
                type="button"
                aria-pressed={filter() === g.id}
                onClick={() => setFilter(g.id)}
              >
                {t(g.label)} <span class="muted">{count(g.id)}</span>
              </button>
            )}
          </For>
          <Show when={state.routines.length > 0}>
            <button
              class="chip"
              type="button"
              aria-pressed={filter() === "planned"}
              onClick={() => setFilter("planned")}
            >
              {t("plan.filter")}
            </button>
          </Show>
        </div>
        <span class="sp" />
        <select
          class="select"
          aria-label={t("sessions.account")}
          style="width:auto;height:28px;font-size:var(--fs-sm)"
          value={account()}
          onChange={(e) => setAccount(e.currentTarget.value)}
        >
          <option value="">{t("sessions.all_accounts")}</option>
          <For each={state.accounts}>{(a) => <option value={a.id}>{a.name}</option>}</For>
        </select>
      </div>

      <Show when={filter() !== "planned"} fallback={<RoutineList />}>
        <div>
          <For each={GROUPS} fallback={null}>
            {(g, gi) => {
              const xs = () => list().filter((s) => g.states.includes(s.state));
              const [shown, setShown] = createSignal(PAGE);
              const group = (
                <>
                  <div class="grp-h">
                    <b>{t(g.label)}</b>
                    <span class="muted">{xs().length}</span>
                  </div>
                  <div class="list">
                    <For each={xs().slice(0, shown())}>
                      {(s, i) => <Row s={s} index={i()} items={items()} />}
                    </For>
                    <Show when={xs().length > shown()}>
                      <button class="more-rows" type="button" onClick={() => setShown(shown() + PAGE)}>
                        {t("sessions.more", { n: xs().length - shown() })}
                      </button>
                    </Show>
                  </div>
                </>
              );
              // The first two groups are built at once; the others only when they near the screen.
              return (
                <Show when={xs().length > 0}>
                  <Show when={gi() >= 2} fallback={group}>
                    <Lazy height={Math.min(xs().length, PAGE) * 58 + 60}>{group}</Lazy>
                  </Show>
                </Show>
              );
            }}
          </For>
          <Places />
          <Show when={list().length === 0 && filter() !== "planned"}>
            <div class="card empty">
              <b>{t("sessions.none")}</b>
              {t("sessions.none_hint")}
            </div>
          </Show>
        </div>
      </Show>
    </main>
  );
}

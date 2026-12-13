import { createEffect, createSignal, For, onCleanup, Show } from "solid-js";
import { send, state } from "../../data";
import { live } from "../../doing/rules";
import { nowSecs, progressGauge, progressWaits, projectName } from "../../format";
import type { AgentStory } from "../../gen/AgentStory";
import type { Autocompact } from "../../gen/Autocompact";
import type { BackgroundTask } from "../../gen/BackgroundTask";
import type { ContextMap } from "../../gen/ContextMap";
import type { Mate } from "../../gen/Mate";
import type { MissionNode } from "../../gen/MissionNode";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SessionState } from "../../gen/SessionState";
import { t } from "../../i18n";
import { href } from "../../router";
import { Icon } from "../../shell/Icon";
import { cacheHit, missLine, modelName } from "./context";
import { Proofs, Unverified, unverifiedTodo } from "./Feed";
import { StatusLine, spent, subscribed } from "./Foot";
import { setPreviewPath } from "./previewState";

const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};

function Node(props: { m: Mate; all: Mate[] }) {
  const kids = () => props.all.filter((x) => x.parent === props.m.id);
  return (
    <li>
      <div class="node">
        <span class={`st ${ST[props.m.state]}`} />
        <Show when={props.m.role === "teammate"} fallback={<span class="who">{props.m.name}</span>}>
          <a class="who" href={href(`/session?s=${encodeURIComponent(props.m.id)}`)}>
            {props.m.name}
          </a>
        </Show>
        <span class="what">{props.m.role}</span>
      </div>
      <Show when={kids().length > 0}>
        <ul>
          <For each={kids()}>{(k) => <Node m={k} all={props.all} />}</For>
        </ul>
      </Show>
    </li>
  );
}

export function ContextView(props: { c: ContextMap; session: string }) {
  const autocompact = (setting: Autocompact) =>
    void send({ cmd: "session", session: props.session, command: { type: "autocompact", setting } });
  const threshold = (e: Event) => {
    const k = Number((e.currentTarget as HTMLInputElement).value);
    if (Number.isFinite(k) && k > 0) autocompact({ quality: Math.round(k * 1000) });
  };
  const used = () => props.c.total_k - props.c.free_k;
  const total = (items: { k: number }[]) => items.reduce((a, i) => a + i.k, 0);
  return (
    <>
      <div class="label">
        {t("session.context")} <span class="sp" />
        <span class="num" style="text-transform:none;letter-spacing:0">
          {used()}k / {props.c.total_k}k
        </span>
      </div>
      <div class="tmap">
        <For each={props.c.groups}>
          {(g) => (
            <div class="col" style={{ flex: `${total(g.items)} 1 0` }}>
              <For each={g.items}>
                {(i) => (
                  <div
                    class={`cell c${g.class}`}
                    style={{ flex: `${i.k} 1 0` }}
                    title={`${i.name} · ${g.name} · ${i.k}k tokens`}
                  >
                    {i.k >= 15 ? i.name : ""}
                  </div>
                )}
              </For>
            </div>
          )}
        </For>
        <div class="col" style={{ flex: `${props.c.free_k} 1 0` }}>
          <div
            class="cell free"
            style="flex:1"
            title={`${t("session.free")} · ${props.c.free_k - props.c.compaction_k}k ${t("session.before_compaction")}`}
          />
        </div>
      </div>
      <Show when={props.c.cache}>
        {(c) => (
          <div class="muted" style="font-size:var(--fs-xs);margin:6px 0">
            {t("session.cache")} {cacheHit(c()) ?? "–"} % · {c().turns} {t("session.cache.calls")} ·{" "}
            {c().read_k}k {t("session.cache.read")} · {c().written_k}k {t("session.cache.written")} ·{" "}
            {c().input_k}k {t("session.cache.input")}
            <Show when={c().misses.length}>
              <div>
                {t("session.cache.misses")} {missLine(c())}
              </div>
            </Show>
          </div>
        )}
      </Show>
      <Show when={props.c.pins.length}>
        <div class="label">{t("session.pins")}</div>
        <ul class="pins">
          <For each={props.c.pins}>{(pin) => <li>{pin}</li>}</For>
        </ul>
      </Show>
      <details class="muted" style="font-size:var(--fs-xs);margin:6px 0">
        <summary>
          {t("session.autocompact")} · {props.c.compaction_k}k
        </summary>
        <div style="display:flex;gap:6px;align-items:center;margin:6px 0">
          <input
            name="autocompact"
            type="number"
            min="1"
            style="width:64px"
            value={props.c.compaction_k}
            aria-label={t("session.autocompact")}
            onChange={threshold}
          />
          k
          <button class="btn sm ghost" type="button" onClick={() => autocompact("on")}>
            on
          </button>
          <button class="btn sm ghost" type="button" onClick={() => autocompact("off")}>
            off
          </button>
        </div>
      </details>
    </>
  );
}

/** `path` relative to the first of `roots` that holds it, as it is when none does. */
export function relPath(path: string, roots: string[]): string {
  for (const root of roots) {
    if (!root) continue;
    const base = root.endsWith("/") ? root : `${root}/`;
    if (path.startsWith(base)) return path.slice(base.length);
  }
  return path;
}

/** The step of the pilot this session runs, as a card; never its raw instruction as a title. */
function Mission(props: { session: string; nodes: MissionNode[]; subscription: boolean }) {
  const act = (type: "task_pause" | "task_resume" | "task_stop", node: number) =>
    void send({ cmd: "session", session: props.session, command: { type, node } });
  return (
    <For each={props.nodes}>
      {(n) => (
        <section>
          <div class="label">
            {t("session.mission")}
            <span class="sp" />
            <Show when={spent(n.cost_micro_usd / 1_000_000, props.subscription)}>
              {(cost) => <span class="dim">{cost()}</span>}
            </Show>
          </div>
          <Show when={n.step} fallback={<div class="todo">{n.title.split("\n")[0]}</div>}>
            {(step) => (
              <>
                <div class="todo">
                  <b>{step().ticket}</b>
                </div>
                <div class="todo">
                  <span class={`st ${n.state === "running" ? "run" : n.state === "done" ? "ok" : "wait"}`} />
                  <span class="dim">
                    {t("session.mission_step", { n: step().index, total: step().count })}
                  </span>{" "}
                  {step().title}
                </div>
                <Show when={step().criteria.length > 0}>
                  <div class="label">{t("session.mission_criteria")}</div>
                  <For each={step().criteria}>
                    {(c) => (
                      <div class={`todo ${c.proved ? "done" : ""}`}>
                        {c.proved ? "✓" : "○"} {c.text}
                      </div>
                    )}
                  </For>
                </Show>
                <Show when={step().files.length > 0}>
                  <div class="label">{t("session.mission_files")}</div>
                  <div class="files">
                    <For each={step().files}>{(f) => <code title={f}>{f}</code>}</For>
                  </div>
                </Show>
              </>
            )}
          </Show>
          <details class="muted mission-prompt">
            <summary>{t("session.mission_prompt")}</summary>
            <pre>{n.title}</pre>
          </details>
          <Show when={n.state !== "done" && n.state !== "failed"}>
            <div>
              <Show
                when={n.state === "parked"}
                fallback={
                  <button class="btn ghost" type="button" onClick={() => act("task_pause", n.node)}>
                    {t("session.mission_pause")}
                  </button>
                }
              >
                <button class="btn ghost" type="button" onClick={() => act("task_resume", n.node)}>
                  {t("session.mission_resume")}
                </button>
              </Show>
              <button class="btn ghost" type="button" onClick={() => act("task_stop", n.node)}>
                {t("session.mission_stop")}
              </button>
            </div>
          </Show>
        </section>
      )}
    </For>
  );
}

/** The story of a subagent, asked again on each sign of its life while it is open. */
function Story(props: {
  session: string;
  task: BackgroundTask;
  story: AgentStory | undefined;
  onBack: () => void;
}) {
  createEffect(() => {
    void props.task.seen_at;
    void props.task.ended_at;
    void send({ cmd: "session", session: props.session, command: { type: "agent_view", id: props.task.id } });
  });
  const lines = () => (props.story?.id === props.task.id ? props.story.lines : []);
  return (
    <section>
      <div class="label">
        <button class="btn ghost" type="button" onClick={() => props.onBack()}>
          ← {t("session.tasks")}
        </button>{" "}
        {props.task.name} <span class="dim">{props.task.doing ?? props.task.label}</span>
      </div>
      <Show when={lines().length > 0} fallback={<p class="muted">{t("session.tasks_running")}</p>}>
        <For each={lines()}>
          {(line) => (
            <pre
              class={line.role === "assistant" ? "" : "muted"}
              style="white-space:pre-wrap;font-size:var(--fs-xs);margin:0 0 6px"
            >
              {line.role === "tool" ? `⎿ ${line.text}` : line.role === "user" ? `> ${line.text}` : line.text}
            </pre>
          )}
        </For>
      </Show>
    </section>
  );
}

const QUIET = 60;

function Tasks(props: { session: string; tasks: BackgroundTask[]; story: AgentStory | undefined }) {
  const [open, setOpen] = createSignal<string | null>(null);
  const [now, setNow] = createSignal(Math.floor(Date.now() / 1000));
  const timer = setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000);
  onCleanup(() => clearInterval(timer));
  const running = () => props.tasks.filter((x) => x.ended_at === null).length;
  const took = (x: BackgroundTask) => live((x.ended_at ?? now()) - x.started_at);
  const cls = (x: BackgroundTask) =>
    x.state === "failed" || x.state === "paused"
      ? "bad"
      : x.state === "done"
        ? "ok"
        : x.asking || now() - (x.seen_at ?? x.started_at) >= QUIET
          ? "stuck"
          : "run";
  const opened = () => props.tasks.find((x) => x.id === open());
  return (
    <Show
      when={opened()}
      fallback={
        <section>
          <div class="label">
            {t("session.tasks")} <span class="n">{props.tasks.length}</span>
            <span class="sp" />
            <Show when={running() > 0}>
              <button
                class="btn ghost sm"
                type="button"
                onClick={() =>
                  void send({ cmd: "session", session: props.session, command: { type: "stop_background" } })
                }
              >
                {t("session.tasks_stop")}
              </button>
            </Show>
          </div>
          <For each={props.tasks}>
            {(x) => (
              <Show
                when={x.kind === "agent"}
                fallback={
                  <details class="task">
                    <summary class="task-line">
                      <span class={`st ${cls(x)}`} />
                      <span class="task-name">{x.label || x.name}</span>
                      <span class="dim">{x.label && x.label !== x.name ? x.name : ""}</span>
                      <span class="task-took">{took(x)}</span>
                    </summary>
                    <pre class="muted" style="white-space:pre-wrap;font-size:var(--fs-xs)">
                      {x.report || t("session.tasks_running")}
                    </pre>
                  </details>
                }
              >
                <button class={`task-line ${cls(x)}`} type="button" onClick={() => setOpen(x.id)}>
                  <span class={`st ${cls(x)}`} />
                  <span class="task-name">{x.name}</span>
                  <span class="dim">
                    {x.doing ?? x.label}
                    {x.tool ? ` · ${x.tool}` : ""}
                  </span>
                  <span class="task-took">{took(x)}</span>
                </button>
              </Show>
            )}
          </For>
        </section>
      }
    >
      {(task) => (
        <Story session={props.session} task={task()} story={props.story} onBack={() => setOpen(null)} />
      )}
    </Show>
  );
}

export function Panel(props: { d: SessionDetail; open: boolean; onClose: () => void }) {
  createEffect(() => {
    if (props.open)
      void send({ cmd: "session", session: props.d.head.id, command: { type: "mission_view" } });
  });
  const todoClass = (s: SessionState) => (s === "done" ? "done" : s === "working" ? "now" : "");
  const subscription = () => subscribed(props.d.head, props.d.quota);
  const cost = () => spent(props.d.head.cost, subscription());
  return (
    <aside class="panel" aria-label={t("session.panel")} hidden={!props.open}>
      <div class="ph">
        <b>{t("session.panel_title")}</b>
        <button class="btn ghost icon" type="button" title={t("queue.close")} onClick={props.onClose}>
          <Icon name="x" />
        </button>
      </div>
      <Show when={props.d.todos.length > 0}>
        <section>
          <div class="label">{t("session.todos")}</div>
          <div>
            <For each={props.d.todos}>
              {(todo) => (
                <div class={`todo ${todoClass(todo.state)}`}>
                  <span class={`st ${ST[todo.state]}`} />
                  {todo.text}
                  <Show when={unverifiedTodo(todo)}>
                    {" "}
                    <Unverified />
                  </Show>
                  <Proofs proofs={todo.proofs} project={props.d.head.project} />
                </div>
              )}
            </For>
          </div>
        </section>
      </Show>
      <Show when={(props.d.mission?.length ?? 0) > 0}>
        <Mission session={props.d.head.id} nodes={props.d.mission ?? []} subscription={subscription()} />
      </Show>
      <Show when={(props.d.tasks?.length ?? 0) > 0}>
        <Tasks session={props.d.head.id} tasks={props.d.tasks ?? []} story={props.d.story} />
      </Show>
      <Show when={props.d.team.length > 0}>
        <section>
          <div class="label">{t("session.team")}</div>
          <ul class="tree">
            <For each={props.d.team.filter((m) => m.parent === null)}>
              {(m) => <Node m={m} all={props.d.team} />}
            </For>
          </ul>
        </section>
      </Show>
      <Show when={props.d.files.length > 0}>
        <section>
          <div class="label">
            {t("session.files")} <span class="n">{props.d.files.length}</span>
          </div>
          <div class="files">
            <For each={props.d.files}>
              {(f) => (
                <button type="button" title={f.path} onClick={() => setPreviewPath(f.path)}>
                  <code>{relPath(f.path, [props.d.head.worktree, props.d.head.project])}</code>
                  <Show when={f.added}>
                    <span class="plus">+{f.added}</span>
                  </Show>
                  <Show when={f.removed}>
                    <span class="minus">−{f.removed}</span>
                  </Show>
                </button>
              )}
            </For>
          </div>
        </section>
      </Show>
      <Show when={props.d.context.total_k > 0}>
        <section>
          <ContextView c={props.d.context} session={props.d.head.id} />
        </section>
      </Show>
      <section>
        <div class="label">{t("session.details")}</div>
        <div class="kv">
          <span>{t("session.kv.project")}</span>
          <span>{projectName(props.d.head.project)}</span>
          <span>{t("session.kv.branch")}</span>
          <span>{props.d.head.branch || "—"}</span>
          <Show when={props.d.head.worktree}>
            <span>{t("session.kv.worktree")}</span>
            <span title={props.d.head.worktree}>
              {props.d.head.worktree === props.d.head.project
                ? t("session.kv.worktree_project")
                : t("session.kv.worktree_step")}
            </span>
          </Show>
          <Show when={state.sessions.find((s) => s.id === props.d.head.id)}>
            {(row) => (
              <>
                <span>{t("doing.duration")}</span>
                <span>{live((row().ended_at ?? nowSecs()) - row().started_at)}</span>
              </>
            )}
          </Show>
          <Show when={props.d.head.model}>
            <span>{t("session.kv.model")}</span>
            <span>{modelName(props.d.head.model)}</span>
          </Show>
          <Show when={cost() || props.d.head.budget_pct !== null}>
            <span>{t("session.kv.cost")}</span>
            <span>
              {[
                cost(),
                props.d.head.budget_pct !== null ? `${props.d.head.budget_pct} % ${t("session.budget")}` : "",
              ]
                .filter(Boolean)
                .join(" · ")}
            </span>
          </Show>
          <Show when={props.d.progress}>
            {(p) => (
              <>
                <span>{t("session.kv.progress")}</span>
                <span>{[progressGauge(p()), progressWaits(p())].filter(Boolean).join(" · ")}</span>
              </>
            )}
          </Show>
          <Show when={props.d.head.journal}>
            <span>{t("session.kv.journal")}</span>
            <span>{props.d.head.journal}</span>
          </Show>
          <Show when={props.d.head.host}>
            <span>{t("session.kv.host")}</span>
            <span>{props.d.head.host}</span>
          </Show>
          <Show when={props.d.head.ticket}>
            <span>{t("session.kv.ticket")}</span>
            <span>{props.d.head.ticket}</span>
          </Show>
          <StatusLine d={props.d} />
        </div>
      </section>
    </aside>
  );
}

import { createMemo, createSignal, For, Match, onCleanup, onMount, Show, Switch } from "solid-js";
import { send } from "../../data";
import { compact, live } from "../../doing/rules";
import { clock, exact, nowSecs } from "../../format";
import type { Block } from "../../gen/Block";
import type { Pulse } from "../../gen/Pulse";
import type { Recap } from "../../gen/Recap";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SessionStep } from "../../gen/SessionStep";
import type { Step } from "../../gen/Step";
import type { Todo } from "../../gen/Todo";
import type { Turn } from "../../gen/Turn";
import type { Waiting } from "../../gen/Waiting";
import type { WorkProof } from "../../gen/WorkProof";
import { locale, say, t } from "../../i18n";
import { http } from "../../net";
import { href } from "../../router";
import { groupOf, runsOf } from "../../sessionState";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { branchSession } from "./branch";
import { answerText, conclusionOf } from "./exportText";
import { spent, subscribed } from "./Foot";
import { Markdown } from "./Markdown";
import { setDiffOpen } from "./previewState";
import { Rich } from "./Rich";
import { editPath, StepView } from "./Step";
import { shortPaths } from "./store";

/** What an interrupted turn kept and cut; the buttons are also the letters `r`, `u` and `s` of the input (see `?`). */
function InterruptCard(props: { session: string; b: Extract<Block, { block: "interrupted" }> }) {
  const run = (type: "resume" | "undo" | "stop_background") =>
    void send({ cmd: "session", session: props.session, command: { type } });
  return (
    <div class="interrupt-card">
      <b>{t("session.int.title")}</b>
      <span>{t("session.int.kept", { n: props.b.kept_results, files: props.b.edited.length })}</span>
      <span class="muted">{t("session.int.cut", { n: props.b.cut_calls, bg: props.b.background })}</span>
      <span class="acts">
        <button class="btn" type="button" onClick={() => run("resume")}>
          {t("session.int.resume")}
        </button>
        <button class="btn" type="button" onClick={() => run("undo")}>
          {t("session.int.undo")}
        </button>
        <Show when={props.b.background > 0}>
          <button class="btn" type="button" onClick={() => run("stop_background")}>
            {t("session.int.stop")}
          </button>
        </Show>
      </span>
    </div>
  );
}

function BlockView(props: { b: Block; session: string; folded: boolean }) {
  return (
    <Switch>
      <Match when={props.b.block === "intent" ? (props.b as Extract<Block, { block: "intent" }>) : null}>
        {(x) => (
          <p class="intent">
            <Rich text={x().text} />
          </p>
        )}
      </Match>
      <Match when={props.b.block === "text" ? (props.b as Extract<Block, { block: "text" }>) : null}>
        {(x) => <Markdown class="prose" text={shortPaths(x().text)} />}
      </Match>
      <Match when={props.b.block === "step" ? (props.b as Extract<Block, { block: "step" }>) : null}>
        {(x) => <StepView step={x().step} />}
      </Match>
      <Match when={props.b.block === "findings" ? (props.b as Extract<Block, { block: "findings" }>) : null}>
        {(x) => (
          <ol class="findings">
            <For each={x().findings}>
              {(f) => (
                <li>
                  <details>
                    <summary>
                      <Show when={f.severity}>{(s) => <span class={`sev ${s()}`}>{s()}</span>}</Show>
                      <b>{f.label}</b>
                      <span class="num muted">{f.line ? `${f.file}:${f.line}` : f.file}</span>
                      <Show when={f.outcome}>{(o) => <span class="muted">{o()}</span>}</Show>
                    </summary>
                    <p>{f.summary}</p>
                    <p class="muted">{f.failure_scenario}</p>
                  </details>
                </li>
              )}
            </For>
          </ol>
        )}
      </Match>
      <Match
        when={props.b.block === "interrupted" ? (props.b as Extract<Block, { block: "interrupted" }>) : null}
      >
        {(x) => <InterruptCard session={props.session} b={x()} />}
      </Match>
      <Match when={props.b.block === "progress" ? (props.b as Extract<Block, { block: "progress" }>) : null}>
        {(x) => (
          <Show when={x().done.length > 0 || x().doing.length > 0 || x().next}>
            <details class="progress" open={!props.folded}>
              <summary>
                <Switch>
                  <Match when={x().done.length > 0}>
                    {t("progress.done")} :{" "}
                    <For each={x().done}>
                      {(item, at) => (
                        <>
                          {at() > 0 ? " · " : ""}
                          {item}
                          <Show when={x().unverified.includes(item)}>
                            {" "}
                            <Unverified />
                          </Show>
                        </>
                      )}
                    </For>
                  </Match>
                  <Match when={x().doing.length > 0}>
                    {t("progress.doing")} : {x().doing.join(" · ")}
                  </Match>
                  <Match when={x().next}>
                    {t("progress.next")} : {x().next}
                  </Match>
                </Switch>
              </summary>
              <Show when={x().done.length > 0 && x().doing.length > 0}>
                <div class="muted">
                  {t("progress.doing")} : {x().doing.join(" · ")}
                </div>
              </Show>
              <Show when={(x().done.length > 0 || x().doing.length > 0) && x().next}>
                <div class="muted">
                  {t("progress.next")} : {x().next}
                </div>
              </Show>
            </details>
          </Show>
        )}
      </Match>
      <Match when={props.b.block === "notice" ? (props.b as Extract<Block, { block: "notice" }>) : null}>
        {(x) => (
          <div class={`notice ${x().level === "compact" ? "info" : x().level}`}>
            {say(x().text)}
            <Show when={x().level === "compact"}>
              {" "}
              <button
                class="btn sm ghost"
                type="button"
                title={t("session.full_title")}
                onClick={() =>
                  void send({ cmd: "session", session: props.session, command: { type: "full" } })
                }
              >
                {t("session.full")}
              </button>
            </Show>
          </div>
        )}
      </Match>
    </Switch>
  );
}

/** A todo claimed done with nothing to prove it. */
export function unverifiedTodo(todo: Todo): boolean {
  return todo.state === "done" && todo.proofs.length === 0;
}

/** What proves a done thing, each opened by a click: the diff of a commit, the output of a
 * verification, the pull request, the capture. */
export function Proofs(props: { proofs: WorkProof[]; project: string }) {
  const [open, setOpen] = createSignal<number | null>(null);
  const [text, setText] = createSignal("");
  const query = (path: string, q: string) => `/api/${path}?p=${encodeURIComponent(props.project)}&${q}`;
  const toggle = async (at: number, proof: WorkProof) => {
    if (open() === at) return setOpen(null);
    setOpen(at);
    if (proof.kind === "check") return setText(`$ ${proof.command}  → ${proof.exit_code}\n${proof.excerpt}`);
    if (proof.kind !== "commit") return;
    setText("…");
    const res = await http(query("commit", `q=${encodeURIComponent(proof.sha)}`));
    setText(res.ok ? await res.json() : t("session.proof.missing"));
  };
  const label = (proof: WorkProof) =>
    proof.kind === "commit"
      ? `commit ${proof.sha.slice(0, 7)}`
      : proof.kind === "check"
        ? proof.command
        : proof.kind === "pull_request"
          ? `PR ${proof.state}`
          : proof.path.split("/").pop();
  return (
    <span class="proofs">
      <For each={props.proofs}>
        {(proof, at) => (
          <Switch>
            <Match when={proof.kind === "pull_request" && proof}>
              {(pr) => (
                <a class="proof" href={pr().url} target="_blank" rel="noreferrer">
                  {label(pr())}
                </a>
              )}
            </Match>
            <Match when={proof.kind === "capture" && proof}>
              {(shot) => (
                <a
                  class="proof"
                  href={query("capture", `path=${encodeURIComponent(shot().path)}`)}
                  target="_blank"
                  rel="noreferrer"
                >
                  {label(shot())}
                </a>
              )}
            </Match>
            <Match when={true}>
              <button class="proof" type="button" onClick={() => void toggle(at(), proof)}>
                {label(proof)}
              </button>
              <Show when={open() === at()}>
                <pre class="proof-out">{text()}</pre>
              </Show>
            </Match>
          </Switch>
        )}
      </For>
    </span>
  );
}

/** What a done thing shows when nothing proves it, in amber. */
export function Unverified() {
  return <span class="unverified">{t("session.unverified")}</span>;
}

/** « n fichiers modifiés »; the tests, the proofs, the time and the cost open under it. */
function RecapView(props: { r: Recap; project: string; subscription: boolean }) {
  return (
    <details class="recap">
      <summary>
        <Show when={props.r.files > 0} fallback={exact(props.r.secs)}>
          {t("session.recap_files", { n: props.r.files })}
        </Show>
      </summary>
      <Show when={props.r.tests}>
        <span>{props.r.tests}</span>
      </Show>
      <Show when={props.r.files > 0 && props.r.proofs.length === 0}>
        <Unverified />
      </Show>
      <Proofs proofs={props.r.proofs} project={props.project} />
      <Show when={props.r.files > 0}>
        <span class="num">{exact(props.r.secs)}</span>
      </Show>
      <Show when={spent(props.r.cost, props.subscription)}>
        {(cost) => <span class="num">{cost()}</span>}
      </Show>
    </details>
  );
}

function WaitingView(props: { w: Waiting }) {
  const [now, setNow] = createSignal(nowSecs());
  onMount(() => {
    const timer = setInterval(() => setNow(nowSecs()), 1000);
    onCleanup(() => clearInterval(timer));
  });
  return (
    <div class="waiting">
      <span class="st run" />
      <span>
        <b>{say(props.w.what)}</b> · <span class="num">{live(now() - props.w.since)}</span>
      </span>
    </div>
  );
}

/** `✻ Mijotage… (22 s · ↓ 2.1k tokens · réfléchi 1 s)`: a verb for the whole wait of the turn, another at each step. */
function PulseView(props: { p: Pulse; first: boolean }) {
  const [now, setNow] = createSignal(nowSecs());
  onMount(() => {
    const timer = setInterval(() => setNow(nowSecs()), 1000);
    onCleanup(() => clearInterval(timer));
  });
  const thought = () =>
    props.p.thought + (props.p.thinking_since === null ? 0 : now() - props.p.thinking_since);
  const tally = () =>
    [
      now() - props.p.since > 0 ? live(now() - props.p.since) : "",
      props.p.tokens > 0 ? t("session.pulse.tokens", { n: compact(props.p.tokens) }) : "",
      thought() > 0 ? t("session.pulse.thought", { n: live(thought()) }) : "",
      props.first ? t("session.pulse.esc") : "",
    ].filter(Boolean);
  return (
    <div class="waiting pulse">
      <span class="st run" />
      <span>
        <b>
          {props.p.hook != null
            ? say(props.p.hook)
            : props.p.phase
              ? `${say(`session.phase.${props.p.phase.name}`)}…`
              : `${t(props.p.thinking_since === null ? "session.pulse.working" : "session.pulse.thinking")}…`}
        </b>
        <Show when={tally().length > 0}>
          {" "}
          <span class="num">({tally().join(" · ")})</span>
        </Show>
        <Show when={props.p.phase}>
          {(phase) => (
            <>
              {" "}
              <a href={href(`/session?s=${phase().session}`)}>{t("session.phase.open")}</a>
            </>
          )}
        </Show>
      </span>
    </div>
  );
}

/** The seconds a step took, read from the end of its summary (« 41 verts · 38 s », « 1 min 4 s »); 0 if it does not say. */
function secsOf(step: Step): number {
  const m = /(?:^|· )(?:(\d+) min ?)?(?:(\d+) s)?$/.exec(step.summary ?? "");
  return m ? Number(m[1] ?? 0) * 60 + Number(m[2] ?? 0) : 0;
}

/** « Lu 4 fichiers, cherché « data: », lancé 2 commandes · 3 s » on one grey line; open, each step as usual. */
function StepGroup(props: { steps: Step[] }) {
  const of = (kind: Step["kind"]) => props.steps.filter((s) => s.kind === kind);
  /** The pattern of a lone search, without its quotes. */
  const pattern = () => {
    const greps = of("grep");
    return greps.length === 1 ? (/`"?([^`"]+)"?`/.exec(greps[0]?.title ?? "")?.[1] ?? "") : "";
  };
  const label = () => {
    const greps = of("grep");
    const said = [
      of("reasoning").length ? t("session.group.think") : "",
      of("read").length ? t("session.group.read", { n: of("read").length }) : "",
      pattern()
        ? t("session.group.grep_one", { what: pattern() })
        : greps.length
          ? t("session.group.grep", { n: greps.length })
          : "",
      of("bash").length ? t("session.group.bash", { n: of("bash").length }) : "",
      of("other").length ? t("session.group.other", { n: of("other").length }) : "",
    ]
      .filter(Boolean)
      .join(", ");
    return said.charAt(0).toUpperCase() + said.slice(1);
  };
  const secs = () => props.steps.reduce((n, s) => n + secsOf(s), 0);
  return (
    <details class="z zg">
      <summary>
        <Show when={props.steps.some((s) => s.status === "running")}>
          <span class="st run" />
        </Show>
        <span class="what">{label()}</span>
        <Show when={secs() > 0}>
          <span class="zg-time">· {exact(secs())}</span>
        </Show>
      </summary>
      <div class="body">
        <For each={props.steps}>{(step) => <StepView step={step} />}</For>
      </div>
    </details>
  );
}

/** The edits of a run in one card: each file with its lines added and removed, and its diff in the panel. */
function EditCard(props: { steps: Step[] }) {
  return (
    <div class="edits">
      <For each={props.steps}>
        {(step) => (
          <div class="edit">
            <Show when={step.status === "running"} fallback={<Icon name="file" />}>
              <span class="st run" />
            </Show>
            <span class="edit-path">{editPath(step)}</span>
            <span class="edit-n">
              <Show when={step.added}>
                <span class="plus">+{step.added}</span>
              </Show>
              <Show when={step.removed}>
                <span class="minus">−{step.removed}</span>
              </Show>
            </span>
            <button
              class="btn ghost sm"
              type="button"
              onClick={() => setDiffOpen({ from: "steps", path: editPath(step) })}
            >
              {t("session.diff.see")}
            </button>
          </div>
        )}
      </For>
    </div>
  );
}

const NOTIFICATION = /<task-notification>([\s\S]*?)<\/task-notification>/g;

const REMINDER = /<system-reminder>([\s\S]*?)<\/system-reminder>/g;
/** A whole message the harness sends in the person's place: the demand of a structured answer. */
const ENFORCE = /^\[structured-output-enforce\]/;
/** The sentence of method tmrw puts before the task of a phase (`tmrw-core/src/autonomy/method.rs`). */
const DIRECTIVE =
  /^(?:Frame first: |Deliver exactly the scope, |Run every proof command |Judge the diff cold, |Follow the method of the plugin )[^\n]*(?:\n+|$)/;
/** The card of a step the pilot hands to an agent (`tmrw-core/src/autonomy/planner.rs`): `# Task` then its title. */
const TASK = /^# Task\n([^\n]*)\n?([\s\S]*)$/;

/** A prompt as the person wrote it, the background tasks tmrw told the model ended in it, and the instructions of tmrw
 * itself (reminders, method, structured output) that the thread folds into one gray line. */
export function splitPrompt(text: string): {
  typed: string;
  ended: { what: string; failed: boolean }[];
  harness: string[];
  task: { title: string; body: string } | null;
} {
  const ended = [...text.matchAll(NOTIFICATION)].map((m) => {
    const tag = (name: string) =>
      new RegExp(`<${name}>([\\s\\S]*?)</${name}>`).exec(m[1] ?? "")?.[1]?.trim() ?? "";
    const summary = tag("summary");
    return { what: /"([^"]*)"/.exec(summary)?.[1] ?? summary, failed: tag("status") !== "completed" };
  });
  const harness = [...text.matchAll(REMINDER)].map((m) => (m[1] ?? "").trim());
  let typed = text.replace(NOTIFICATION, "").replace(REMINDER, "").trim();
  const directive = DIRECTIVE.exec(typed);
  if (directive) {
    harness.push(directive[0].trim());
    typed = typed.slice(directive[0].length).trim();
  }
  if (ENFORCE.test(typed)) {
    harness.push(typed);
    typed = "";
  }
  const card = TASK.exec(typed);
  const task = card ? { title: (card[1] ?? "").trim(), body: (card[2] ?? "").trim() } : null;
  if (task) typed = "";
  return { typed, ended, harness, task };
}

/** The actions of a turn (ADR 0024): copy its answer, branch from it, rewind to it. */
const turnActs = defineActions("turn", (text: string, branch: () => void, rewind: () => void): Act[] => [
  ...(text
    ? [
        {
          id: "copy",
          label: t("session.copy"),
          run: () => void navigator.clipboard?.writeText(text).then(() => toast(t("session.insp.copied"))),
        },
      ]
    : []),
  { id: "branch", label: t("session.branch"), run: branch },
  { id: "rewind", label: t("session.rewind.here"), run: rewind, danger: true },
]);

export function TurnView(props: {
  turn: Turn;
  session: string;
  project: string;
  last: boolean;
  waiting: Waiting | null;
  /** The turn that runs, while no dialog waits for an answer. */
  pulse: Pulse | null;
  back: number;
  /** The prompts up to this turn, which a branch from here keeps. */
  turns: number;
  /** The session runs on a subscription: its costs read « inclus ». */
  subscription: boolean;
  /** The step of its ticket the session runs, which its card names « Étape 2/5 ». */
  step?: SessionStep;
}) {
  const runs = runsOf();
  const rewind = () => {
    void send({
      cmd: "session",
      session: props.session,
      command: { type: "rewind", back: props.back, conversation: true, code_since: props.back },
    });
    toast(t("session.rewind.done"));
  };
  const branch = () => (
    <button
      class="linkish"
      type="button"
      onClick={() => void branchSession(props.session, "", props.last ? undefined : props.turns)}
    >
      {t("session.branch")}
    </button>
  );
  const prompt = createMemo(() => splitPrompt(props.turn.user.text));
  const menu = useActionMenu<true>();
  const acts = () =>
    turnActs(
      answerText(props.turn),
      () => void branchSession(props.session, "", props.last ? undefined : props.turns),
      rewind,
    );
  return (
    <div class="turn">
      <Show when={menu.menu()}>{(m) => <ActionMenu at={m()} acts={acts()} close={menu.close} />}</Show>
      <For each={prompt().ended}>
        {(task) => (
          <div class="notice">
            {t(task.failed ? "session.bg_failed" : "session.bg_done", { what: task.what })}
          </div>
        )}
      </For>
      <Show when={prompt().harness.length > 0}>
        <details class="harness">
          <summary>{t("session.harness")}</summary>
          <pre>{shortPaths(prompt().harness.join("\n\n"))}</pre>
        </details>
      </Show>
      <Show when={prompt().task}>
        {(task) => (
          <details class="harness task-card">
            <summary>
              {props.step
                ? t("session.task_card_n", { n: props.step.index, of: props.step.count, title: task().title })
                : t("session.task_card", { title: task().title })}
            </summary>
            <pre>{shortPaths(task().body)}</pre>
          </details>
        )}
      </Show>
      <Show when={prompt().typed || props.turn.user.attachments.length > 0}>
        <div class="you-row">
          <div class="you">
            <Markdown text={shortPaths(prompt().typed)} />
            <Show when={props.turn.user.attachments.length > 0}>
              <div class="files">
                <For each={props.turn.user.attachments}>
                  {(name) => (
                    <span class="atch">
                      <span class="att-ico">
                        <Icon name="file" />
                      </span>
                      <span class="att-name">
                        <b>{name}</b>
                      </span>
                    </span>
                  )}
                </For>
              </div>
            </Show>
          </div>
          <div class="you-meta">
            <span>{clock(props.turn.user.at)}</span>
            <button class="linkish" type="button" title={t("session.rewind.here")} onClick={rewind}>
              {t("session.rewind.short")}
            </button>
            {branch()}
          </div>
        </div>
      </Show>
      <div class="agent" {...menu.on(true)}>
        {/* A finished turn behind the last one keeps its prompt and answer; its steps shrink to their line. */}
        <For each={runs(props.turn.blocks)}>
          {(run) => {
            const first = run[0] as Block;
            const steps = () => (run as Extract<Block, { block: "step" }>[]).map((b) => b.step);
            return (
              <Switch
                fallback={
                  <BlockView
                    b={first}
                    session={props.session}
                    folded={!props.last && props.turn.recap !== null}
                  />
                }
              >
                <Match when={groupOf(first) === "edits"}>
                  <EditCard steps={steps()} />
                </Match>
                <Match when={groupOf(first) === "tools"}>
                  <StepGroup steps={steps()} />
                </Match>
              </Switch>
            );
          }}
        </For>
        <Show when={answerText(props.turn) || props.turn.recap}>
          <div class="msg-foot">
            <span class="acts">
              <Show when={answerText(props.turn)}>
                {(text) => (
                  <button
                    class="linkish"
                    type="button"
                    title={t("session.copy_title")}
                    onClick={() =>
                      void navigator.clipboard?.writeText(text()).then(() => toast(t("session.insp.copied")))
                    }
                  >
                    {t("session.copy")}
                  </button>
                )}
              </Show>
              <button class="linkish" type="button" title={t("session.rewind.here")} onClick={rewind}>
                {t("session.rewind.short")}
              </button>
              {branch()}
            </span>
            <Show when={props.turn.recap}>
              {(r) => <RecapView r={r()} project={props.project} subscription={props.subscription} />}
            </Show>
          </div>
        </Show>
      </div>
      <Show
        when={props.last && props.pulse}
        fallback={<Show when={props.last && props.waiting}>{(w) => <WaitingView w={w()} />}</Show>}
      >
        {(p) => <PulseView p={p()} first={props.turns <= 1} />}
      </Show>
    </div>
  );
}

/** The exit card of a finished session: what it did, what stays open, how to resume it. */
export function ExitCard(props: { d: SessionDetail }) {
  const h = () => props.d.head;
  const secs = () => props.d.turns.reduce((sum, turn) => sum + (turn.recap?.secs ?? 0), 0);
  const tests = () => [...props.d.turns].reverse().find((turn) => turn.recap?.tests)?.recap?.tests ?? null;
  const open = () => props.d.todos.filter((todo) => todo.state !== "done");
  const working = () => props.d.team.filter((mate) => mate.state === "working");
  const summary = createMemo(() => conclusionOf(props.d));
  const answered = () => props.d.answered;
  return (
    <div class="exit-card">
      <Show when={summary().length > 0} fallback={<b>{t("session.exit_nothing")}</b>}>
        <div class="exit-sum">
          <Markdown class="prose" text={shortPaths(summary().join("\n\n"))} />
        </div>
      </Show>
      <Show when={answered().length > 0}>
        <div class="exit-list">
          <b>{t("session.exit_decisions")}</b>
          <ul>
            <For each={answered()}>
              {(a) => (
                <li>
                  {a.question} → <b>{a.answer}</b>
                </li>
              )}
            </For>
          </ul>
        </div>
      </Show>
      <Show when={props.d.files.length > 0}>
        <div class="exit-list">
          <b>{t("session.recap_files", { n: props.d.files.length })}</b>
          <ul>
            <For each={props.d.files.slice(0, 8)}>
              {(f) => (
                <li>
                  <code>{shortPaths(f.path)}</code>
                </li>
              )}
            </For>
          </ul>
        </div>
      </Show>
      <div class="exit-meta">
        <Show when={props.d.turns.length > 1}>
          <span class="num">{t("session.exit_turns", { n: props.d.turns.length })}</span>
        </Show>
        <Show when={secs() > 0}>
          <span class="num">{exact(secs())}</span>
        </Show>
        <Show when={spent(h().cost, subscribed(h(), props.d.quota))}>
          {(cost) => <span class="num muted">{cost()}</span>}
        </Show>
        <Show when={tests()}>
          <span class="ok">{tests()}</span>
        </Show>
        <Show when={open().length > 0 || working().length > 0}>
          <span class="open">
            {t("session.exit_open", { todos: open().length, agents: working().length })}
          </span>
        </Show>
      </div>
    </div>
  );
}

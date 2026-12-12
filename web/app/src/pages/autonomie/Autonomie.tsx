import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";
import { ActMark } from "../../activity/Activity";
import { act } from "../../activity/store";
import { asksYou, refusalQuiet, send, state } from "../../data";
import { AgentLine } from "../../doing/Agent";
import { isWorking, sessionTitle } from "../../doing/rules";
import { age, ago, nowSecs, projectName } from "../../format";
import type { AutonomyChoice } from "../../gen/AutonomyChoice";
import type { AutonomySetting } from "../../gen/AutonomySetting";
import type { AutonomyView } from "../../gen/AutonomyView";
import type { Pilot } from "../../gen/Pilot";
import type { Session } from "../../gen/Session";
import { locale, t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { href, navigate, project } from "../../router";
import { toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import { backlogStamp, loadBacklog } from "../backlog/backlog";
import { covered, typing } from "../backlog/keys";
import { EmptyBig } from "../shared/EmptyBig";
import { type Engine, engineOf, type Row, rowsOf, STAGES, type Stage } from "./engine";
import { LevelSheet } from "./LevelSheet";
import "./autonomie.css";
import { Rich } from "../session/Rich";

const REFRESH_MS = 15_000;

interface Diagnostic {
  id: string;
  severity: "blocks" | "waits";
  title: string;
  note: string;
  fix?: { label: string; run: () => void };
}

/** The project the screen speaks of: the one in scope, else the first of the projects in scope. */
function useProject(): () => string {
  return createMemo(() => {
    const scoped = state.projects.find((p) => p.id === project()) ?? state.projects[0];
    return scoped?.id ?? "";
  });
}

/** The sentence and the lead of the state of the engine, said by the words of the person. */
function say(e: Engine): { title: string; lead: string } {
  const next = e.next ?? "";
  switch (e.state) {
    case "running":
      return {
        title: t("au.s.running", { n: e.working }),
        lead: t("au.s.running_lead", { n: e.queued, next }),
      };
    case "ready":
      return { title: t("au.s.ready", { n: e.queued }), lead: t("au.s.ready_lead", { next }) };
    case "waiting":
      return { title: t("au.s.waiting"), lead: t("au.s.waiting_lead", { n: e.queued }) };
    case "blocked":
      return { title: t("au.s.blocked"), lead: t("au.s.blocked_lead") };
    case "paused":
      return {
        title: t(state.settings.autopilot ? "au.s.paused" : "au.s.paused_all"),
        lead: t("au.s.paused_lead"),
      };
    case "quota":
      return { title: t("au.s.quota"), lead: t("au.s.quota_lead") };
    case "empty":
      return { title: t("au.s.empty"), lead: t("au.s.empty_lead") };
    case "offline":
      return { title: t("au.s.offline"), lead: t("au.s.offline_lead") };
  }
}

const orb = (e: Engine): string =>
  e.state === "running"
    ? "run"
    : e.state === "blocked" || e.state === "offline"
      ? "bad"
      : e.state === "ready"
        ? "ok"
        : e.state === "empty"
          ? ""
          : "warn";

/** One value of a setting, in a sentence. */
/** "2,1" in French, "2.1" in English: megabytes as gigabytes with one decimal. */
const gigabytes = (mb: number): string =>
  new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 }).format(Math.round(mb / 102.4) / 10);

const valueText = (s: AutonomySetting): string =>
  s.key === "concurrency" ? t("au.v.places", { n: Number(s.value) }) : t(`au.v.${s.value}` as "au.v.held");

const stateOfWork = (s: Session): string =>
  ({
    working: t("au.s_run"),
    done: t("au.s_done"),
    failed: t("au.s_failed"),
    waiting: t("au.s_wait"),
    idle: t("au.s_idle"),
    queued: t("au.s_queued"),
    paused: t("au.s_paused"),
  })[s.state];

/** The work of one item: the work that leads it, then its linked work, each one a click away. */
function Work(props: { row: Row; titles: { id: string; project: string; title: string }[] }) {
  return (
    <div class="au-det">
      <b>{t("au.work")}</b>
      <Show when={props.row.work.length > 0} fallback={<p class="muted">{t("au.work_none")}</p>}>
        <ul class="au-work">
          <For each={props.row.work}>
            {(s) => (
              <li>
                <Show
                  when={isWorking(s)}
                  fallback={
                    <>
                      <span class="au-wt">{sessionTitle(s, props.titles, t("au.untitled"))}</span>
                      <span class="muted">{stateOfWork(s)}</span>
                      <a class="btn sm" href={href(`/session?s=${s.id}`)}>
                        {t("au.open")}
                      </a>
                    </>
                  }
                >
                  <AgentLine s={s} />
                </Show>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <a class="btn sm ghost" href={href(`/work?item=${props.row.item.id}`, props.row.item.project)}>
        {t("au.in_work")}
      </a>
    </div>
  );
}

/** The six segments of an item: what it went through, where it stands, what is left. */
function Track(props: { row: Row }) {
  const at = () => STAGES.indexOf(props.row.stage);
  return (
    <div class="au-trk">
      <span class="au-seg" aria-hidden="true">
        <For each={STAGES}>
          {(_, i) => <i classList={{ d: i() < at() || props.row.status === "done", c: i() === at() }} />}
        </For>
      </span>
      <span class={`au-where ${props.row.status}`}>
        {t(`au.st.${props.row.stage}`)}
        {props.row.status === "wait" || props.row.status === "blocked"
          ? ` · ${t(`au.w.${props.row.status}` as "au.w.wait")}`
          : ""}
      </span>
    </div>
  );
}

/** The shape of the page while the backlog and the settings load. */
function Skeletons() {
  return (
    <div class="au-wait" aria-busy="true">
      <SkeletonWord />
      <Skeleton width="40%" height="28px" />
      <Skeleton height="64px" />
      <For each={[0, 1, 2, 3]}>{() => <Skeleton height="48px" />}</For>
    </div>
  );
}

export default function Autonomie() {
  const pid = useProject();
  const info = () => state.projects.find((p) => p.id === pid());
  const [backlog, { refetch: refetchBacklog }] = createResource(
    () => ({ p: project(), v: backlogStamp() }),
    loadBacklog,
    { initialValue: null },
  );
  const [view, { refetch: refetchView }] = createResource(
    () => (pid() ? { p: pid(), level: info()?.level, pilot: info()?.pilot } : false),
    (k): Promise<AutonomyView> => getJson(`/api/autonomy?p=${encodeURIComponent(k.p)}`),
  );
  const timer = setInterval(() => {
    void refetchBacklog();
    void refetchView();
  }, REFRESH_MS);
  onCleanup(() => clearInterval(timer));

  const items = createMemo(() => {
    const b = backlog();
    return b && b !== "error" ? b.items.filter((i) => i.project === pid()) : [];
  });
  const rows = createMemo(() => rowsOf(items(), state.sessions));
  const projectWork = createMemo(() => state.sessions.filter((s) => s.project === pid() && isWorking(s)));
  const failed = () => backlog() === "error" || !!view.error;
  const loading = () => backlog() === null || (view.loading && !view());

  // The pause the person just asked for shows at once; it gives way to what the daemon says.
  const [asked, setAsked] = createSignal<Pilot | null>(null);
  createEffect(
    on(
      () => info()?.pilot,
      () => setAsked(null),
      { defer: true },
    ),
  );
  const pilot = (): Pilot => asked() ?? info()?.pilot ?? "always";
  /** The Autopilot switch of the menu stops every project: this one too, whatever its own pilot. */
  const allOff = () => !state.settings.autopilot;
  const engine = createMemo(() =>
    engineOf(rows(), allOff() ? "off" : pilot(), view()?.stop ?? null, failed(), projectWork().length),
  );
  const setPilot = (next: Pilot, label: string) => {
    const was = pilot();
    void act({
      label,
      target: "au-pilot",
      key: "au-pilot",
      apply: () => {
        setAsked(next);
        return () => setAsked(null);
      },
      run: () => refusalQuiet({ cmd: "set_pilot", project: pid(), pilot: next }),
      undo: () => send({ cmd: "set_pilot", project: pid(), pilot: was }),
    });
  };
  const paused = () => allOff() || pilot() === "off";
  const toggle = () => {
    if (!paused()) return setPilot("off", t("au.paused_set"));
    if (allOff()) {
      void send({ cmd: "set_autopilot_global", enabled: true });
      toast(t("view.pilot_on"), { undo: () => void send({ cmd: "set_autopilot_global", enabled: false }) });
    }
    if (pilot() === "off") setPilot("always", t("au.resumed_set"));
  };

  const conflicts = () => (view()?.settings ?? []).filter((s) => s.chosen !== null);
  /** Writes a level in the settings of tmrw for this project, then reads the screen again. */
  const writeLevel = (level: AutonomyChoice, label: string, failed: string) =>
    act({
      label,
      target: "au-level",
      key: "au-level",
      run: async () =>
        (await refusalQuiet({
          cmd: "set_setting",
          scope: pid(),
          key: "level",
          value: { t: "text", v: level },
        })) && failed,
    }).then((ok) => ok && void refetchView());
  const fixLevel = () => {
    const level = view()?.level;
    if (level) void writeLevel(level, t("au.fixed"), t("au.fix_failed"));
  };
  // A level that asks for every change cannot be answered in the background: the next one writes alone in the worktree.
  const allow = () => void writeLevel("validate_deliveries", t("au.allowed"), t("au.allow_failed"));
  const publish = () =>
    void act({
      label: t("au.published"),
      target: "au-git",
      key: "au-git",
      run: async () => (await refusalQuiet({ cmd: "git_publish", project: pid() })) && t("au.publish_failed"),
    }).then((ok) => ok && void refetchView());
  const [identity, setIdentity] = createSignal(false);
  const [name, setName] = createSignal("");
  const [email, setEmail] = createSignal("");
  const saveIdentity = (e: SubmitEvent) => {
    e.preventDefault();
    void act({
      label: t("au.id_saved"),
      target: "au-git",
      key: "au-git",
      run: async () =>
        (await refusalQuiet({ cmd: "git_identity", project: pid(), name: name(), email: email() })) &&
        t("au.id_failed"),
    }).then((ok) => {
      if (!ok) return;
      setIdentity(false);
      void refetchView();
    });
  };

  const diagnostics = createMemo((): Diagnostic[] => {
    const out: Diagnostic[] = [];
    const stop = view()?.stop;
    const go = (to: string) => () => navigate(to);
    // The button of the head resumes: the line only says why nothing runs.
    if (paused())
      out.push({
        id: "paused",
        severity: "waits",
        title: t(allOff() ? "au.d.paused_all" : "au.d.paused"),
        note: t("au.d.paused_note"),
      });
    if (stop?.kind === "question")
      out.push({
        id: "question",
        severity: "blocks",
        title: t("au.d.question"),
        note: t("au.d.question_note"),
        fix: { label: t("au.d.answer"), run: go("/") },
      });
    if (stop?.kind === "irreversible")
      out.push({
        id: "irreversible",
        severity: "blocks",
        title: t("au.d.irreversible"),
        note: t("au.d.irreversible_note"),
        fix: { label: t("au.d.answer"), run: go("/") },
      });
    if (stop?.kind === "failures")
      out.push({
        id: "failures",
        severity: "blocks",
        title: t("au.d.failures", { title: stop.detail ?? "" }),
        note: t("au.d.failures_note"),
        fix: { label: t("au.d.see"), run: go("/work") },
      });
    if (stop?.kind === "sources")
      out.push({
        id: "sources",
        severity: "blocks",
        title: t("au.d.sources"),
        note: t("au.d.sources_note", { why: stop.detail ?? "" }),
        fix: { label: t("au.d.set"), run: go("/settings") },
      });
    if (stop?.kind === "quota")
      out.push({
        id: "quota",
        severity: "waits",
        title: t("au.d.quota"),
        note: t("au.d.quota_note"),
        fix: { label: t("au.d.account"), run: go("/capacity") },
      });
    if (
      stop?.kind === "failures" &&
      view()?.settings.some((x) => x.key === "permissions" && x.value === "cautious")
    )
      out.push({
        id: "headless",
        severity: "blocks",
        title: t("au.d.headless"),
        note: t("au.d.headless_note"),
        fix: { label: t("au.d.allow"), run: allow },
      });
    if (conflicts().length > 0)
      out.push({
        id: "conflict",
        severity: "blocks",
        title: t("au.d.conflict"),
        note: t("au.d.conflict_note", {
          level: t(`lvl.${view()?.level ?? "validate_deliveries"}`),
          n: conflicts().length,
        }),
        fix: { label: t("au.d.fix"), run: fixLevel },
      });
    const review = rows().filter((r) => r.stage === "review").length;
    if (review > 0)
      out.push({
        id: "review",
        severity: "waits",
        title: t("au.d.review", { n: review }),
        note: t("au.d.review_note"),
        fix: { label: t("au.d.see"), run: go("/work") },
      });
    const git = view()?.git;
    if (git && rows().length > 0) {
      if (git.identity_missing)
        out.push({
          id: "identity",
          severity: "waits",
          title: t("au.d.identity"),
          note: t("au.d.identity_note"),
          fix: { label: t("au.d.identity_set"), run: () => setIdentity(!identity()) },
        });
      if (!git.has_origin && git.can_publish)
        out.push({
          id: "no_remote",
          severity: "waits",
          title: t("au.d.no_remote"),
          note: t("au.d.no_remote_note"),
          fix: { label: t("au.d.publish"), run: publish },
        });
    }
    const memory = view()?.memory;
    if (memory)
      out.push({
        id: "memory",
        severity: "waits",
        title: t("au.d.memory", { free: gigabytes(memory.free_mb) }),
        note: t("au.d.memory_note", { need: gigabytes(memory.need_mb) }),
      });
    if (engine().state === "ready" && out.length === 0)
      out.push({
        id: "idle",
        severity: "waits",
        title: t("au.d.idle", { n: engine().queued }),
        note: t("au.d.idle_note"),
      });
    return out;
  });

  const counts = createMemo(() => {
    const by: Record<Stage, Row[]> = {
      todo: [],
      questions: [],
      building: [],
      checking: [],
      review: [],
      done: [],
    };
    for (const r of rows()) by[r.stage].push(r);
    return by;
  });
  /** One count of what waits for my answer: the items I clarify with you and the questions of the project in the inbox,
   * never less than the one the pilot stops for. */
  const asking = () =>
    state.decisions.filter(
      (d) => d.project === pid() && asksYou(d) && (d.kind === "question" || d.kind === "scoping"),
    ).length;
  const stageCount = (s: Stage) =>
    s === "questions"
      ? Math.max(counts().questions.length + asking(), view()?.stop?.kind === "question" ? 1 : 0)
      : counts()[s].length;
  const [opened, setOpened] = createSignal<string | null>(null);
  const [changing, setChanging] = createSignal(false);
  const walk = (by: number) => {
    const all = [...document.querySelectorAll<HTMLElement>(".au-it")];
    const at = all.indexOf(document.activeElement as HTMLElement);
    all[at < 0 ? (by > 0 ? 0 : all.length - 1) : Math.max(0, Math.min(all.length - 1, at + by))]?.focus();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey || typing(e.target) || covered() || changing()) return;
    const key = e.key.toLowerCase();
    if (key === "j" || key === "k") walk(key === "j" ? 1 : -1);
    else if (key === "p" && engine().state !== "empty" && engine().state !== "offline") toggle();
    else return;
    e.preventDefault();
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));
  const history = createMemo(() =>
    rows()
      .filter((r) => r.stage === "done")
      .sort((a, b) => b.item.updated_at - a.item.updated_at)
      .slice(0, 5),
  );
  const open = createMemo(() => rows().filter((r) => r.stage !== "done"));
  const level = (): AutonomyChoice => view()?.level ?? info()?.level ?? "validate_deliveries";

  return (
    <main class="page pg-au">
      <Show when={failed()}>
        <ErrorCard what={t("au.what")} retry={() => (void refetchBacklog(), void refetchView())} />
      </Show>
      <Show
        when={pid() && !loading() && backlog() !== "error"}
        fallback={
          <Show when={loading() && !failed()}>
            <Skeletons />
          </Show>
        }
      >
        <p class="crumb">{t("au.crumb", { project: projectName(pid()) })}</p>
        <header class="au-head">
          <span class={`au-orb ${orb(engine())}`} aria-hidden="true" />
          <div class="au-say">
            <h1>{say(engine()).title}</h1>
            <p>{say(engine()).lead}</p>
            <Show when={view()?.pace}>
              {(pace) => (
                <small class="muted">
                  {t("au.pace", { n: pace().running, m: pace().places })}
                  {pace().reason ? ` · ${pace().reason}` : ""}
                </small>
              )}
            </Show>
          </div>
          <Show when={engine().state !== "empty" && engine().state !== "offline"}>
            <div class="au-pause">
              <button class="btn primary" type="button" onClick={toggle}>
                {paused() ? t("au.resume") : t("au.pause")}
                <ActMark target="au-pilot" />
              </button>
              <small>{paused() ? t("au.resume_note") : t("au.pause_note")}</small>
            </div>
          </Show>
        </header>

        <section>
          <h2>{t("au.why")}</h2>
          <div class="card au-why">
            <Show
              when={diagnostics().length > 0}
              fallback={
                <div class="au-dx">
                  <span class="au-dot ok" />
                  <div>
                    <b>{t("au.why_none")}</b>
                    <span>{engine().state === "empty" ? t("au.why_empty_note") : t("au.why_none_note")}</span>
                  </div>
                </div>
              }
            >
              <For each={diagnostics()}>
                {(d) => (
                  <div class="au-dx">
                    <span class={`au-dot ${d.severity === "blocks" ? "bad" : "warn"}`} />
                    <div>
                      <b>{d.title}</b>
                      <span>{d.note}</span>
                    </div>
                    <Show when={d.fix}>
                      {(fix) => (
                        <button class="btn sm" type="button" onClick={fix().run}>
                          {fix().label}
                        </button>
                      )}
                    </Show>
                  </div>
                )}
              </For>
            </Show>
            <Show when={identity() && view()?.git.identity_missing}>
              <form class="au-id" onSubmit={saveIdentity}>
                <input
                  name="name"
                  class="input"
                  required
                  autocomplete="name"
                  aria-label={t("au.id_name")}
                  placeholder={t("au.id_name")}
                  value={name()}
                  onInput={(e) => setName(e.currentTarget.value)}
                />
                <input
                  name="email"
                  class="input"
                  required
                  type="email"
                  autocomplete="email"
                  aria-label={t("au.id_email")}
                  placeholder={t("au.id_email")}
                  value={email()}
                  onInput={(e) => setEmail(e.currentTarget.value)}
                />
                <button class="btn" type="submit">
                  {t("au.id_save")}
                  <ActMark target="au-git" />
                </button>
              </form>
            </Show>
          </div>
        </section>

        <Show
          when={rows().length > 0}
          fallback={
            <EmptyBig
              title={t("au.empty_t")}
              text={t("au.empty_text")}
              actions={[
                { label: t("au.empty_new"), run: () => navigate("/new") },
                { label: t("au.empty_list"), run: () => navigate("/work") },
              ]}
            />
          }
        >
          <section>
            <h2>
              {t("au.pipe")}
              <small>{t("au.pipe_n", { n: rows().length })}</small>
            </h2>
            <div class="au-stages">
              <For each={STAGES}>
                {(s) => (
                  <div class="au-stage">
                    <span class="au-n">{stageCount(s)}</span>
                    <b>{t(`au.st.${s}`)}</b>
                    <span>{t(`au.stn.${s}`)}</span>
                  </div>
                )}
              </For>
            </div>
            <div class="card au-items" data-content>
              <For each={[...open(), ...history().slice(0, 2)]}>
                {(r) => (
                  <div class="au-row" classList={{ done: r.status === "done" }}>
                    <button
                      class="au-it"
                      type="button"
                      aria-expanded={opened() === r.item.id}
                      onClick={() => setOpened(opened() === r.item.id ? null : r.item.id)}
                    >
                      <span class="au-t">
                        <b>
                          <Rich text={r.item.title} />
                        </b>
                        <Show when={engine().next === r.item.title && r.stage === "todo"}>
                          <span class="au-chip">{t("au.next")}</span>
                        </Show>
                      </span>
                      <Track row={r} />
                      <span class="au-sn">{age(r.item.updated_at) || ago(r.item.updated_at)}</span>
                    </button>
                    <Show when={opened() === r.item.id}>
                      <Work row={r} titles={items()} />
                    </Show>
                  </div>
                )}
              </For>
            </div>
          </section>
        </Show>

        <section>
          <h2>{t("au.set")}</h2>
          <div class="card au-set">
            <div class="au-sr">
              <span class="au-k">{t("au.set_level")}</span>
              <span class="au-v">
                <b>{t(`lvl.${level()}`)}</b>
                <small>{t(`lvl.${level()}_note`)}</small>
              </span>
              <button class="btn sm" type="button" aria-haspopup="dialog" onClick={() => setChanging(true)}>
                {t("au.change")}
                <ActMark target="au-level" />
              </button>
            </div>
            <For each={view()?.settings ?? []}>
              {(s) => (
                <div class="au-sr" classList={{ bad: s.chosen !== null }}>
                  <span class="au-k">{t(`au.k.${s.key}`)}</span>
                  <span class="au-v">
                    <b>{valueText(s)}</b>
                    <small>
                      {t(`au.src.${s.source}`)}
                      <Show when={s.chosen}>
                        {(c) => ` · ${t("au.chosen", { value: valueText({ ...s, value: c() }) })}`}
                      </Show>
                    </small>
                  </span>
                </div>
              )}
            </For>
          </div>
        </section>

        <section>
          <h2>{t("au.hist")}</h2>
          <div class="card au-hist" data-content>
            <Show when={history().length > 0} fallback={<p class="muted">{t("au.hist_none")}</p>}>
              <For each={history()}>
                {(r) => (
                  <a href={href(`/work?item=${r.item.id}`, r.item.project)}>
                    <b>
                      <Rich text={r.item.title} />
                    </b>
                    <span class="muted">{ago(r.item.updated_at, nowSecs())}</span>
                  </a>
                )}
              </For>
            </Show>
          </div>
        </section>

        <Show when={changing()}>
          <LevelSheet
            project={pid()}
            current={level()}
            legacy={conflicts().length > 0}
            settings={view()?.settings ?? []}
            onClose={() => setChanging(false)}
            applied={() => void refetchView()}
          />
        </Show>

        <details class="au-tech">
          <summary>{t("au.tech")}</summary>
          <p>
            <b>{t("au.tech_stop")}</b>{" "}
            {view()?.stop
              ? `${view()?.stop?.kind}${view()?.stop?.detail ? ` · ${view()?.stop?.detail}` : ""}`
              : t("au.tech_none")}
          </p>
          <ul class="mono">
            <For each={view()?.settings ?? []}>
              {(s) => (
                <li>
                  {s.key} = {s.value} ({s.source}
                  {s.chosen ? `, ${s.chosen}` : ""})
                </li>
              )}
            </For>
          </ul>
        </details>
      </Show>
    </main>
  );
}

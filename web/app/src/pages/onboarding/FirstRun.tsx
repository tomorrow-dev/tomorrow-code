import { createEffect, createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import { refusal, state } from "../../data";
import { projectName } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { Command } from "../../gen/Command";
import type { FirstRunAnswer } from "../../gen/FirstRunAnswer";
import type { SetupReport } from "../../gen/SetupReport";
import { t } from "../../i18n";
import { http } from "../../net";
import { createResource } from "../../resource";
import { href, navigate, param, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { setNewProjectOpen } from "../../ui";
import { Skeleton } from "../../ui/Skeleton";
import { bumpBacklog, loadBacklog } from "../backlog/backlog";
import { plainText } from "../session/md";
import { listen } from "../view/assist";
import "./first-run.css";

const SHOWN = 5;
const EXAMPLES = ["first.ex1", "first.ex2", "first.ex3"] as const;
const STARTED = "tmrw.first.started";

/** A sentence cut for the screen, without its Markdown marks: a very long step title wraps on two lines, the rest
 * stays in the tooltip. */
const clip = (text: string, max = 120): string => {
  const plain = plainText(text);
  return plain.length > max ? `${plain.slice(0, max - 1).trimEnd()}…` : plain;
};

/**
 * First launch of a project, in three screens: the idea in one sentence, the plan to accept, the first win with its
 * before and after. The product decides stack, folder and steps; the person only says yes. Leaving halfway resumes at
 * the same screen.
 */
export default function FirstRun() {
  const [data, { refetch }] = createResource(() => ({ p: "", v: 0 }), loadBacklog, { initialValue: null });
  const [busy, setBusy] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  const [goal, setGoal] = createSignal("");
  const [heard, setHeard] = createSignal<number | null>(null);
  const [dropped, setDropped] = createSignal<ReadonlySet<string>>(new Set());
  const [editing, setEditing] = createSignal(false);
  let stopListening: (() => void) | null = null;
  onCleanup(() => stopListening?.());

  const loaded = () => {
    const d = data();
    return d && d !== "error" ? d : null;
  };
  const pending = () => loaded()?.first_run ?? [];
  const [chosen, setChosen] = createSignal<string | null>(null);
  // The project the page is about: the one picked here, else the one in scope; never another one by default.
  // With nothing in scope and one project waiting, that one.
  const at = () => {
    const wanted = chosen() ?? project();
    const list = pending();
    return list.find((f) => f.project === wanted) ?? (wanted || list.length !== 1 ? undefined : list[0]);
  };
  // A project just created reaches the list a moment later: it is read again a few times.
  let tries = 0;
  createEffect(() => {
    if (!loaded() || at() || !param("project") || param("win") || tries >= 8) return;
    const timer = setTimeout(() => {
      tries += 1;
      void refetch();
    }, 1000);
    onCleanup(() => clearTimeout(timer));
  });
  const draft = createMemo(() => {
    const found = at();
    return (loaded()?.items ?? []).filter((i) => i.project === found?.project && i.status === "proposed");
  });
  const steps = () => draft().slice(0, SHOWN);
  const kept = () => steps().filter((i) => !dropped().has(i.id));

  const send = async (command: Command): Promise<boolean> => {
    setBusy(true);
    setFailed(false);
    const why = await refusal(command);
    setBusy(false);
    if (why !== null) {
      setFailed(true);
      return false;
    }
    bumpBacklog();
    await refetch();
    return true;
  };
  const answer = (found: string, step: FirstRunAnswer) =>
    send({ cmd: "first_run", project: found, answer: step });

  const speak = () => {
    if (stopListening) return stopListening();
    stopListening = listen({
      text: (s) => setGoal((now) => `${now} ${s}`.trim()),
      tick: setHeard,
      end: () => {
        stopListening = null;
        setHeard(null);
      },
    });
  };
  // The repository of the project is read only now, on the person's request; an empty sentence reads the project.
  const propose = async () => {
    const found = at();
    if (!found) return;
    // A sentence changed after a first plan replaces that plan.
    for (const item of draft()) await send({ cmd: "backlog_remove", id: item.id });
    setEditing(false);
    await answer(found.project, { step: "draft", goal: goal().trim() || null });
  };
  // "Looks good": the steps left unchecked are dropped, the rest is accepted, the project is set up with a balanced
  // autonomy, and the page waits for the first result.
  const accept = async () => {
    const found = at();
    if (!found) return;
    const project = found.project;
    for (const id of dropped()) await send({ cmd: "backlog_remove", id });
    if (!(await answer(project, { step: "accept" }))) return;
    await answer(project, { step: "kind", greenfield: false });
    await answer(project, { step: "autonomy", level: "validate_deliveries" });
    try {
      sessionStorage.setItem(`${STARTED}.${project}`, String(Math.floor(Date.now() / 1000)));
    } catch {}
    navigate(`/start?win=1`, { project });
  };
  const toggle = (id: string) =>
    setDropped((s) => {
      const next = new Set(s);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  // A folder with something in it is imported first; only an empty one is asked what to create.
  const [stack] = createResource(
    () => at()?.project,
    async (p: string) => {
      const res = await http(`/api/setup?p=${encodeURIComponent(p)}`, undefined, { background: true });
      return res.ok ? ((await res.json()) as SetupReport).stack.length : 0;
    },
  );
  const existing = () => {
    const p = state.projects.find((x) => x.id === at()?.project);
    return !!p && (!!p.repo || !!p.backlog_file || p.tickets > 0 || (stack() ?? 0) > 0);
  };

  const planning = () => draft().length > 0 && !editing();
  const screen = (): 1 | 2 | 3 => (param("win") ? 3 : planning() ? 2 : 1);

  return (
    <main class="page pg-first">
      <Show when={screen() === 3 && project()}>
        <Win project={project()} />
      </Show>
      <Show when={screen() !== 3 && at()}>
        {(found) => (
          <section class="card card-pad first" aria-busy={busy()}>
            <p class="muted first-n">{t("first.step", { n: screen() })}</p>
            <Show when={screen() === 1}>
              <Show
                when={!busy()}
                fallback={
                  <div class="first-wait" role="status">
                    <h1>
                      {goal().trim()
                        ? t("first.thinking")
                        : t("first.reading", { name: projectName(found().project) })}
                    </h1>
                    <Skeleton height="44px" />
                  </div>
                }
              >
                <Show
                  when={existing()}
                  fallback={
                    <>
                      <h1>{t("first.q")}</h1>
                      <p class="first-lead">{t("first.lead")}</p>
                    </>
                  }
                >
                  <h1>{t("first.import_t", { name: projectName(found().project) })}</h1>
                  <p class="first-lead">{t("first.import_lead")}</p>
                  <button
                    class="btn primary first-go"
                    type="button"
                    onClick={() => {
                      setGoal("");
                      void propose();
                    }}
                  >
                    {t("first.import_go")}
                  </button>
                  <h2 class="first-or">{t("first.or")}</h2>
                </Show>
                <form
                  class="first-goal"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (goal().trim()) void propose();
                  }}
                >
                  <div class="first-box">
                    <textarea
                      name="first-task"
                      class="input"
                      rows="3"
                      value={heard() === null ? goal() : t("first.listening", { n: heard() ?? 0 })}
                      placeholder={t("first.ph")}
                      aria-label={existing() ? t("first.or") : t("first.q")}
                      onInput={(e) => setGoal(e.currentTarget.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
                          e.preventDefault();
                          if (goal().trim()) void propose();
                        }
                      }}
                    />
                    <Show when={"SpeechRecognition" in window || "webkitSpeechRecognition" in window}>
                      <button
                        class={`ib ${heard() === null ? "" : "on"}`}
                        type="button"
                        title={t("first.mic")}
                        aria-label={t("first.mic")}
                        onClick={speak}
                      >
                        <Icon name="mic" />
                      </button>
                    </Show>
                  </div>
                  <Show when={!existing()}>
                    <div class="first-chips" role="group">
                      <For each={EXAMPLES}>
                        {(k) => (
                          <button class="chip" type="button" onClick={() => setGoal(t(k))}>
                            {t(k)}
                          </button>
                        )}
                      </For>
                    </div>
                  </Show>
                  <Show when={failed()}>
                    <div class="first-fail" role="alert">
                      <b>{t("first.fail_t")}</b>
                      <small>{t("first.fail_d")}</small>
                    </div>
                  </Show>
                  <button
                    class="btn first-go"
                    classList={{ primary: !existing() }}
                    type="submit"
                    disabled={!goal().trim()}
                  >
                    {failed() ? t("first.retry") : t("first.start")}
                  </button>
                </form>
                <Show when={!existing()}>
                  <button class="first-link" type="button" onClick={() => setNewProjectOpen(true)}>
                    {t("first.import")}
                  </button>
                </Show>
              </Show>
            </Show>
            <Show when={screen() === 2}>
              <h1>{t("first.plan")}</h1>
              <p class="first-lead">{t("first.plan_d")}</p>
              <Show when={goal().trim()}>
                <section class="first-sec">
                  <h2>{t("first.build")}</h2>
                  <p>{clip(goal().trim(), 240)}</p>
                </section>
              </Show>
              <section class="first-sec">
                <h2>{t("first.where")}</h2>
                <p class="first-path">
                  {state.projects.find((p) => p.id === found().project)?.path ?? projectName(found().project)}
                </p>
              </section>
              <section class="first-sec">
                <h2>{t("first.steps", { n: steps().length })}</h2>
                <ul class="first-steps">
                  <For each={steps()}>
                    {(item: BacklogItem) => (
                      <li>
                        <label title={plainText(item.title)}>
                          <input
                            name="step"
                            type="checkbox"
                            checked={!dropped().has(item.id)}
                            onChange={() => toggle(item.id)}
                          />
                          <span>{clip(item.title)}</span>
                        </label>
                      </li>
                    )}
                  </For>
                </ul>
              </section>
              <Show when={failed()}>
                <div class="first-fail" role="alert">
                  <b>{t("first.plan_fail_t")}</b>
                  <small>{t("first.plan_fail_d")}</small>
                </div>
              </Show>
              <button
                class="btn primary first-go"
                type="button"
                disabled={busy() || kept().length === 0}
                onClick={() => void accept()}
              >
                {t("first.go")}
              </button>
              <button class="first-link" type="button" disabled={busy()} onClick={() => setEditing(true)}>
                {t("first.change")}
              </button>
            </Show>
          </section>
        )}
      </Show>
      <Show when={screen() !== 3 && !at() && pending().length > 0}>
        <section class="card card-pad first first-pick">
          <h1>{t("first.pick_q")}</h1>
          <div class="first-choices">
            <For each={pending()}>
              {(f) => (
                <button class="btn" type="button" onClick={() => setChosen(f.project)}>
                  {projectName(f.project)}
                </button>
              )}
            </For>
          </div>
        </section>
      </Show>
    </main>
  );
}

/** Third screen: the first step delivered, with its before and after, and a small celebration. */
function Win(props: { project: string }) {
  const [data, { refetch }] = createResource(() => ({ p: props.project, v: 0 }), loadBacklog, {
    initialValue: null,
  });
  const started = (() => {
    try {
      return Number(sessionStorage.getItem(`${STARTED}.${props.project}`)) || 0;
    } catch {
      return 0;
    }
  })();
  const poll = setInterval(() => void refetch(), 4000);
  onCleanup(() => clearInterval(poll));
  const items = () => {
    const d = data();
    return d && d !== "error" ? d.items.filter((i) => i.project === props.project) : [];
  };
  const first = () => items().find((i) => i.status === "done" && i.updated_at >= started);
  const next = () => items().find((i) => i.status === "todo" || i.status === "doing");
  const minutes = (item: BacklogItem) => Math.max(1, Math.round((item.updated_at - started) / 60));
  const shot = (item: BacklogItem, which: "before" | "after") =>
    `/api/backlog/proof?p=${encodeURIComponent(item.project)}&id=${encodeURIComponent(item.id)}&shot=${which}`;
  return (
    <section class="card card-pad first first-win" aria-live="polite">
      <p class="muted first-n">{t("first.step", { n: 3 })}</p>
      <Show
        when={first()}
        fallback={
          <div class="first-wait" role="status">
            <h1>{t("first.building")}</h1>
            <Skeleton height="14px" />
            <Skeleton height="14px" width="70%" />
            <small class="muted">{t("first.building_d")}</small>
            <a class="first-link" href={href("/work", props.project)}>
              {t("first.to_work")}
            </a>
          </div>
        }
      >
        {(item) => (
          <>
            <span class="first-seal" aria-hidden="true">
              <Icon name="check" />
            </span>
            <span class="first-confetti" aria-hidden="true">
              <For each={Array.from({ length: 14 }, (_, i) => i)}>{(i) => <i style={{ "--i": i }} />}</For>
            </span>
            <h1>{t("first.win_t")}</h1>
            <p class="first-lead">
              {t(item().proof?.before || item().proof?.after ? "first.win_d" : "first.win_d_nopic", {
                n: minutes(item()),
              })}
            </p>
            <section class="first-sec">
              <h2>{t("first.delivered")}</h2>
              <p title={plainText(item().title)}>{clip(item().title)}</p>
            </section>
            <Show when={item().proof?.before || item().proof?.after}>
              <div class="first-shots">
                <Show when={item().proof?.before}>
                  <figure>
                    <img loading="lazy" alt={t("first.before")} src={shot(item(), "before")} />
                    <figcaption class="muted">{t("first.before")}</figcaption>
                  </figure>
                </Show>
                <Show when={item().proof?.after}>
                  <figure>
                    <img loading="lazy" alt={t("first.after")} src={shot(item(), "after")} />
                    <figcaption class="muted">{t("first.after")}</figcaption>
                  </figure>
                </Show>
              </div>
            </Show>
            <a
              class="btn primary first-go"
              href={item().proof?.link ?? href(`/work?item=${item().id}`, props.project)}
              target={item().proof?.link ? "_blank" : undefined}
              rel="noreferrer"
            >
              {t("first.open")}
            </a>
            <Show when={next()}>
              {(n) => (
                <a
                  class="btn first-go"
                  href={href(`/work?item=${n().id}`, props.project)}
                  title={plainText(n().title)}
                >
                  {t("first.next", { title: clip(n().title, 40) })}
                </a>
              )}
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}

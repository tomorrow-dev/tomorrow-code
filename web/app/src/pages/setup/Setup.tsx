import { createEffect, createSignal, For, Show } from "solid-js";
import { refusal, state } from "../../data";
import { projectName } from "../../format";
import type { Backlog } from "../../gen/Backlog";
import type { Command } from "../../gen/Command";
import type { SetupReport } from "../../gen/SetupReport";
import { type Key, t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { href, navigate, project } from "../../router";
import { Skeleton } from "../../ui/Skeleton";
import "../../ui/autonomy.css";
import "../onboarding/first-run.css";

/**
 * The optional setup of a project: what was read in its repository (nothing is written to read it), the few questions
 * that follow, each with the proof found and the recommended answer already ticked, and what git still lacks.
 */
export default function Setup() {
  const at = () => project() || (state.projects.length === 1 ? state.projects[0]?.id : "") || "";
  const [report, { refetch }] = createResource(at, (p: string) =>
    p ? getJson<SetupReport>(`/api/setup?p=${encodeURIComponent(p)}`) : Promise.resolve(null),
  );
  const [chosen, setChosen] = createSignal<Record<string, string>>({});
  const [busy, setBusy] = createSignal(false);
  const [editing, setEditing] = createSignal(false);
  const [name, setName] = createSignal("");
  const [email, setEmail] = createSignal("");
  // The recommended answer, the first one, is ticked until the person picks another.
  const picked = (id: string, options: string[]) => chosen()[id] ?? options[0] ?? "";
  createEffect(() => {
    at();
    setChosen({});
    setEditing(false);
  });

  const run = async (command: Command) => {
    setBusy(true);
    const why = await refusal(command);
    setBusy(false);
    if (why === null) await refetch();
    return why === null;
  };
  // The tasks as Travail counts them, once the list is tracked; the count the reading found until then.
  const [board] = createResource(at, (p: string) =>
    p ? getJson<Backlog>(`/api/backlog?${new URLSearchParams({ p, status: "todo", limit: "1" })}`) : null,
  );
  const tickets = () => {
    const c = board()?.counts;
    return c ? c.todo + c.doing + c.done : 0;
  };
  const move = (e: KeyboardEvent, id: string, options: string[], i: number) => {
    const d =
      e.key === "ArrowDown" || e.key === "ArrowRight"
        ? 1
        : e.key === "ArrowUp" || e.key === "ArrowLeft"
          ? -1
          : 0;
    if (!d) return;
    e.preventDefault();
    const next = (i + d + options.length) % options.length;
    setChosen((c) => ({ ...c, [id]: options[next] ?? "" }));
    ((e.currentTarget as HTMLElement).parentElement?.children[next] as HTMLElement | undefined)?.focus();
  };
  const save = async (r: SetupReport) => {
    const answers = Object.fromEntries(r.questions.map((q) => [q.id, picked(q.id, q.options)]));
    if (await run({ cmd: "setup", project: r.project, answers })) setEditing(false);
  };

  return (
    <main class="page pg-first">
      <section class="card card-pad first" aria-busy={busy()}>
        <Show when={at()} fallback={<p class="first-lead">{t("setup.none")}</p>}>
          <h1>{t("setup.title")}</h1>
          <p class="muted">{projectName(at())}</p>
          <Show
            when={report()}
            fallback={
              <Show when={report.error} fallback={<Skeleton height="120px" />}>
                <p class="first-fail" role="alert">
                  {t("setup.fail")}
                </p>
              </Show>
            }
          >
            {(r) => (
              <>
                <Show
                  when={!r().done || editing()}
                  fallback={
                    <div role="status">
                      <h2>{t("setup.done_t")}</h2>
                      <p class="first-lead">{t("setup.done_d")}</p>
                      <button class="btn" type="button" onClick={() => setEditing(true)}>
                        {t("setup.edit")}
                      </button>
                      <a class="first-link" href={href("/")}>
                        {t("setup.home")}
                      </a>
                    </div>
                  }
                >
                  <p class="first-lead">{t("setup.lead")}</p>
                  <Show when={r().stack.length > 0}>
                    <p class="muted">
                      {t("setup.stack", {
                        stack: r()
                          .stack.map((s) => t(`setup.s.${s}` as Key))
                          .join(", "),
                      })}
                    </p>
                  </Show>
                  <For each={r().questions}>
                    {(q) => (
                      <section class="first-sec">
                        <h2 id={`setup-${q.id}`}>{t(`setup.q.${q.id}` as Key)}</h2>
                        <For
                          each={q.evidence}
                          fallback={
                            <p class="muted">
                              <small>{t("setup.e.none")}</small>
                            </p>
                          }
                        >
                          {(e) => (
                            <p class="muted">
                              <small>
                                {t(`setup.e.${e.kind}` as Key, {
                                  value: e.kind === "tickets" && tickets() ? tickets() : e.value,
                                  place: e.place,
                                })}
                              </small>
                            </p>
                          )}
                        </For>
                        <div class="first-opts" role="radiogroup" aria-labelledby={`setup-${q.id}`}>
                          <For each={q.options}>
                            {(o, i) => (
                              <button
                                type="button"
                                role="radio"
                                class="lvl-card"
                                aria-checked={picked(q.id, q.options) === o}
                                tabindex={picked(q.id, q.options) === o ? 0 : -1}
                                onClick={() => setChosen((c) => ({ ...c, [q.id]: o }))}
                                onKeyDown={(e) => move(e, q.id, q.options, i())}
                              >
                                <b>
                                  {q.id === "autonomy"
                                    ? t(`lvl.${o}` as Key)
                                    : t(`setup.o.${q.id}.${o}` as Key)}
                                  <Show when={i() === 0}>
                                    <span class="tag">{t("setup.reco")}</span>
                                  </Show>
                                </b>
                                <Show when={q.id === "autonomy"}>
                                  <span>{t(`lvl.${o}_note` as Key)}</span>
                                </Show>
                              </button>
                            )}
                          </For>
                        </div>
                      </section>
                    )}
                  </For>
                  <button
                    class="btn primary first-go"
                    type="button"
                    disabled={busy()}
                    onClick={() => void save(r())}
                  >
                    {busy() ? t("setup.saving") : t("setup.save")}
                  </button>
                  <button class="first-link" type="button" onClick={() => navigate("/")}>
                    {t("setup.later")}
                  </button>
                </Show>
                <Show when={r().git.identity_missing || (!r().git.has_origin && r().git.can_publish)}>
                  <section class="first-sec">
                    <h2>{t("setup.git_t")}</h2>
                    <Show when={r().git.identity_missing}>
                      <p class="first-lead">{t("setup.git_who")}</p>
                      <form
                        class="first-choices"
                        onSubmit={(e) => {
                          e.preventDefault();
                          void run({
                            cmd: "git_identity",
                            project: r().project,
                            name: name(),
                            email: email(),
                          });
                        }}
                      >
                        <input
                          name="git-name"
                          class="input"
                          required
                          autocomplete="name"
                          aria-label={t("setup.git_name")}
                          placeholder={t("setup.git_name")}
                          value={name()}
                          onInput={(e) => setName(e.currentTarget.value)}
                        />
                        <input
                          name="git-email"
                          class="input"
                          required
                          type="email"
                          autocomplete="email"
                          aria-label={t("setup.git_email")}
                          placeholder={t("setup.git_email")}
                          value={email()}
                          onInput={(e) => setEmail(e.currentTarget.value)}
                        />
                        <button class="btn" type="submit" disabled={busy()}>
                          {busy() ? t("setup.git_busy") : t("setup.git_save")}
                        </button>
                      </form>
                    </Show>
                    <Show when={!r().git.has_origin && r().git.can_publish}>
                      <p class="first-lead">{t("setup.git_copy")}</p>
                      <button
                        class="btn"
                        type="button"
                        disabled={busy()}
                        onClick={() => void run({ cmd: "git_publish", project: r().project })}
                      >
                        {busy() ? t("setup.git_busy") : t("setup.git_publish")}
                      </button>
                    </Show>
                  </section>
                </Show>
              </>
            )}
          </Show>
        </Show>
      </section>
    </main>
  );
}

import { createEffect, createSignal, For, Show } from "solid-js";
import { refusal, state } from "../../data";
import { projectName } from "../../format";
import type { Command } from "../../gen/Command";
import type { SetupReport } from "../../gen/SetupReport";
import { type Key, t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { href, navigate, project } from "../../router";
import { Skeleton } from "../../ui/Skeleton";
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
                      <fieldset class="first-sec">
                        <legend>
                          <h2>{t(`setup.q.${q.id}` as Key)}</h2>
                        </legend>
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
                                {t(`setup.e.${e.kind}` as Key, { value: e.value, place: e.place })}
                              </small>
                            </p>
                          )}
                        </For>
                        <ul class="first-steps">
                          <For each={q.options}>
                            {(o, i) => (
                              <li>
                                <label>
                                  <input
                                    type="radio"
                                    name={q.id}
                                    checked={picked(q.id, q.options) === o}
                                    onChange={() => setChosen((c) => ({ ...c, [q.id]: o }))}
                                  />
                                  <span>
                                    {t(`setup.o.${q.id}.${o}` as Key)}
                                    {i() === 0 ? ` (${t("setup.reco")})` : ""}
                                  </span>
                                </label>
                              </li>
                            )}
                          </For>
                        </ul>
                      </fieldset>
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
                          class="input"
                          required
                          autocomplete="name"
                          aria-label={t("setup.git_name")}
                          placeholder={t("setup.git_name")}
                          value={name()}
                          onInput={(e) => setName(e.currentTarget.value)}
                        />
                        <input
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

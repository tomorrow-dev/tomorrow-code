import { For, Show } from "solid-js";
import { asksYou, loadState, send, state } from "../../data";
import { projectName } from "../../format";
import { t } from "../../i18n";
import { href } from "../../router";
import { setNewProjectOpen, toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import "./reglages.css";

/** Where the projects live and whether their computers answer. */
export default function Projets() {
  const hostName = (id: string) => state.hosts.find((h) => h.id === id)?.name ?? id;
  const online = (id: string) => state.hosts.find((h) => h.id === id)?.online ?? true;
  const questions = (project: string) =>
    state.decisions.filter((d) => asksYou(d) && d.project === project).length;
  const archive = (id: string) => {
    void send({ cmd: "archive_project", project: id, archived: true });
    toast(t("prj.archived", { name: projectName(id) }), {
      undo: () => void send({ cmd: "archive_project", project: id, archived: false }),
      ms: 6000,
    });
  };
  return (
    <main class="page pg-prj">
      <header class="page-head">
        <div>
          <h1>{t("prj.title")}</h1>
          <p>{t("prj.sub")}</p>
        </div>
        <div class="actions">
          <button class="btn primary" type="button" onClick={() => setNewProjectOpen(true)}>
            {t("prj.new")}
          </button>
        </div>
      </header>
      <Show when={loadState() === "error"}>
        <ErrorCard what={t("prj.what")} retry={() => location.reload()} />
      </Show>
      <Show
        when={loadState() !== "loading"}
        fallback={
          <div class="box prj-list" aria-busy="true">
            <SkeletonWord />
            <For each={[0, 1, 2]}>{() => <Skeleton height="48px" />}</For>
          </div>
        }
      >
        <Show
          when={state.projects.length > 0}
          fallback={
            <div class="empty-big" role="status">
              <b>{t("prj.none")}</b>
              <p>{t("prj.none_h")}</p>
              <button class="btn primary" type="button" onClick={() => setNewProjectOpen(true)}>
                {t("prj.new")}
              </button>
            </div>
          }
        >
          <div class="box prj-list">
            <For each={state.projects}>
              {(p) => (
                <div class="prj-row">
                  <a class="prj-main" href={href("/", p.id)}>
                    <span class={`pdot p${p.color}`} aria-hidden="true" />
                    <span class="prj-t">
                      <b>{projectName(p.id)}</b>
                      <small>
                        {hostName(p.host)} · {online(p.host) ? t("prj.online") : t("prj.offline")}
                      </small>
                    </span>
                  </a>
                  <Show when={questions(p.id) > 0}>
                    <a class="prj-q" href={href("/", p.id)}>
                      {t("prj.questions", { n: questions(p.id) })}
                    </a>
                  </Show>
                  <details class="prj-menu">
                    <summary aria-label={t("prj.menu", { name: projectName(p.id) })}>…</summary>
                    <button type="button" class="btn sm" onClick={() => archive(p.id)}>
                      {t("prj.archive")}
                    </button>
                  </details>
                </div>
              )}
            </For>
          </div>
        </Show>
        <section class="prj-hosts">
          <h2>{t("prj.computers")}</h2>
          <div class="box prj-list">
            <For each={state.hosts}>
              {(h) => (
                <div class="prj-row">
                  <span class="prj-main">
                    <span class={`h-dot ${h.online ? "" : "off"}`} aria-hidden="true" />
                    <span class="prj-t">
                      <b>{h.name}</b>
                      <small>{h.online ? t("prj.online") : t("prj.offline")}</small>
                    </span>
                  </span>
                  <Show when={!h.online}>
                    <a class="btn sm" href={href("/systeme")}>
                      {t("prj.reconnect")}
                    </a>
                  </Show>
                </div>
              )}
            </For>
          </div>
          <a class="btn sm ghost" href={href("/systeme#hotes")}>
            {t("prj.add_computer")}
          </a>
        </section>
      </Show>
    </main>
  );
}

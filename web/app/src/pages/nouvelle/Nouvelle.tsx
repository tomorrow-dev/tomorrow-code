import { createMemo, For, Show } from "solid-js";
import { asksYou, state } from "../../data";
import { isProject, projectName } from "../../format";
import type { Starter } from "../../gen/Starter";
import type { Key } from "../../i18n";
import { say, t } from "../../i18n";
import { createResource } from "../../resource";
import { href, param, project } from "../../router";
import { Icon } from "../../shell/Icon";
import type { IconName } from "../../shell/icons";
import { groupOf, inScope } from "../../shell/scope";
import { CHOICE } from "../../ui/Autonomy";
import { ErrorCard } from "../../ui/ErrorCard";
import { reached } from "../sessions/slots";
import { Resume } from "../shared/Resume";
import { Composer, host, pick, route } from "../view/Composer";
import "./nouvelle.css";
import { getJson } from "../../net";

const AUTONOMY = ["cautious", "balanced", "autonomous"] as const;
const STARTER_ICON: Record<Starter["kind"], IconName> = { paused: "pause", ticket: "target", failed: "x" };

const load = (p: string): Promise<Starter[]> => getJson(`/api/starters?p=${encodeURIComponent(p)}`);

export default function Nouvelle() {
  const scoped = () => state.projects.find((p) => isProject(p.id, project()));
  const [starters, { refetch: refetchStarters }] = createResource(() => scoped()?.id ?? project(), load);
  const hour = new Date().getHours();
  const target = () => state.projects[pick.proj];
  const level = () => AUTONOMY[pick.level] ?? "balanced";
  const inherited = () => target() && CHOICE[level()] === target()?.level;
  const working = (of: (project: string) => boolean) =>
    state.sessions.filter((s) => s.state === "working" && of(s.project)).length;
  const full = createMemo(() => {
    const p = target();
    if (!p) return undefined;
    const group = groupOf(p.id);
    const where = host() || route()?.host;
    const place = route()?.places.find((x) => x.host === where && x.online);
    const machine =
      state.hosts.find((h) => h.id === where || h.name === where) ??
      (where === "local" ? state.hosts[0] : undefined);
    return reached([
      { of: p.id, cap: p.slots, used: working((s) => s === p.id) },
      ...(group
        ? [{ of: group.name, cap: group.slots ?? 0, used: working((s) => groupOf(s)?.id === group.id) }]
        : []),
      ...(place && machine ? [{ of: place.host, cap: machine.slots, used: machine.slots - place.free }] : []),
    ]);
  });
  const running = () => state.sessions.filter((s) => s.state === "working" && inScope(s.project)).length;
  const waiting = createMemo(() => state.decisions.filter((d) => asksYou(d) && inScope(d.project)).length);
  const sorted = () => {
    const all = starters() ?? [];
    return project() ? all : all.filter((_, i) => i % 2 === 0).slice(0, 4);
  };
  const fill = (s: Starter) => {
    const ta = document.querySelector<HTMLTextAreaElement>(".pg-nouvelle textarea");
    if (!ta) return;
    ta.value = s.text;
    ta.dispatchEvent(new Event("input", { bubbles: true }));
    ta.focus();
  };

  return (
    <div class="pg-nouvelle" style="display:contents">
      <main class="page home">
        <div class="hello">
          <h1>
            {hour >= 5 && hour < 18 ? t("new.hello_day") : t("new.hello_evening")}.{" "}
            <span>{t("page.new.q")}</span>
          </h1>
          <p>
            <Show when={scoped()} fallback={<span class="strong">{t("ctx.all")}</span>}>
              {(p) => (
                <>
                  <span class={`pdot p${p().color}`} /> <span class="strong">{projectName(p().id)}</span>
                </>
              )}
            </Show>{" "}
            · {t("new.running", { n: running() })} ·{" "}
            <a href={href("/")}>{t("new.waiting", { n: waiting() })}</a>
          </p>
        </div>

        <Composer variant="new" seed={() => param("q") ?? ""} />
        <div class="what-next" classList={{ full: !!full() }}>
          <Show
            when={full()}
            fallback={
              <>
                <Icon name="right" />
                <span>
                  {t(`lvl.${CHOICE[level()]}`)}
                  {inherited() ? t("new.project_setting") : t("new.this_session")} ·{" "}
                  {t(`new.next.${level()}` as Key)}
                </span>
              </>
            }
          >
            <Icon name="pause" />
            <span>
              {t("new.full", { cap: full()?.cap ?? 0, project: full()?.of ?? "" })}{" "}
              <a href={href(`/settings?s=${target()?.id}`)}>{t("new.change_cap")}</a>
            </span>
          </Show>
        </div>

        <Show when={starters.error}>
          <ErrorCard what={t("new.what_starters")} retry={() => void refetchStarters()} />
        </Show>

        <Resume project={target()?.id ?? project()} />
        <div class="starters">
          <For each={sorted()}>
            {(s) => (
              <button class="starter" type="button" onClick={() => fill(s)}>
                <small>
                  <Icon name={STARTER_ICON[s.kind]} />
                  {say(s.tag)}
                </small>
                <b>{s.title}</b>
                <span>
                  <Show when={!project()}>
                    <span class={`pdot p${state.projects.find((p) => p.id === s.project)?.color ?? 0}`} />{" "}
                    {projectName(s.project)} ·{" "}
                  </Show>
                  {s.sub}
                </span>
              </button>
            )}
          </For>
        </div>
      </main>
    </div>
  );
}

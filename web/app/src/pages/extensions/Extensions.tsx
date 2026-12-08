import { createMemo, createSignal, For, lazy, onCleanup, Show } from "solid-js";
import { send, skillsSeen } from "../../data";
import type { Extension } from "../../gen/Extension";
import type { ExtensionKind } from "../../gen/ExtensionKind";
import type { Extensions } from "../../gen/Extensions";
import type { Key } from "../../i18n";
import { t } from "../../i18n";
import { Lazy } from "../../lazy";
import { createResource } from "../../resource";
import { href, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { ask, toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
import { run } from "./skills";
import "./extensions.css";
import { getJson, http } from "../../net";

const SkillEditor = lazy(() => import("./SkillEditor"));
const SkillInstall = lazy(() => import("./SkillInstall"));

const SECTIONS: { kind: ExtensionKind; title: Key; prefix: string; hint: Key }[] = [
  { kind: "skill", title: "ext.skills", prefix: "/", hint: "ext.skills_hint" },
  { kind: "agent", title: "ext.agents", prefix: "@", hint: "ext.agents_hint" },
  { kind: "mcp", title: "ext.mcp", prefix: "", hint: "ext.mcp_hint" },
  { kind: "hook", title: "ext.hooks", prefix: "", hint: "ext.hooks_hint" },
  { kind: "instruction", title: "ext.instructions", prefix: "", hint: "ext.instructions_hint" },
  { kind: "plugin", title: "ext.plugins", prefix: "", hint: "ext.plugins_hint" },
];

/** The live state of an MCP server, from `/api/v1/mcp`. */
type McpState = {
  name: string;
  status: string;
  restarting?: { attempt: number; next_in_s: number | null };
  error?: string;
};

async function loadMcp(): Promise<Record<string, McpState>> {
  const servers = await getJson<McpState[]>("/api/v1/mcp");
  return Object.fromEntries(servers.map((s) => [s.name, s]));
}

function mcpLabel(s: McpState): string {
  if (s.restarting) {
    const { attempt, next_in_s } = s.restarting;
    return next_in_s == null
      ? t("ext.mcp_restarting", { n: attempt })
      : t("ext.mcp_restarting_next", { n: attempt, s: next_in_s });
  }
  return s.status === "failed" ? t("ext.mcp_down") : t("ext.mcp_connected");
}

const load = (p: string): Promise<Extensions> => getJson(`/api/extensions?p=${encodeURIComponent(p)}`);

/** The cost of a skill in the prompt: its listing line, about four characters a token. */
const tokens = (x: Extension): number => Math.ceil((x.name.length + x.description.length) / 4);

function source(x: Extension): string {
  if (x.scope === "user") return "~/.claude";
  if (x.scope.startsWith("plugin:")) return x.scope.replace("plugin:", "plugin ");
  return t("ext.repo_dir");
}

function Row(props: {
  x: Extension;
  prefix: string;
  onToggle: (on: boolean) => void;
  mcp?: McpState;
  onRestart?: () => void;
  onEdit?: () => void;
  onMove?: () => void;
}) {
  const x = () => props.x;
  const isRepo = () => !!project() && x().scope === project();
  return (
    <div class="xr" classList={{ off: !x().enabled, sk: !!props.onEdit }}>
      <span class="nm">
        <b>
          {props.prefix}
          {x().name}
        </b>
        <Show when={isRepo()}>
          <span class="tg repo">{t("ext.repo")}</span>
        </Show>
        <Show when={x().scope.startsWith("plugin:")}>
          <span class="tg">{x().scope.slice("plugin:".length)}</span>
        </Show>
        <Show when={x().model}>
          <span class="tg">{x().model}</span>
        </Show>
        <Show
          when={props.mcp?.status === "connected" || props.mcp?.status === "failed" || props.mcp?.restarting}
        >
          <span class="tg" title={props.mcp?.error}>
            {mcpLabel(props.mcp!)}
          </span>
          <Show when={props.mcp?.status !== "connected"}>
            <button class="btn sm" type="button" onClick={() => props.onRestart?.()}>
              {t("ext.mcp_restart")}
            </button>
          </Show>
        </Show>
        <small>{x().description}</small>
      </span>
      <Show when={x().kind === "skill"}>
        <span class="use">~{tokens(x())} tok</span>
      </Show>
      <Show when={x().tokens_7d != null}>
        <span class="use">
          <b>{(x().tokens_7d ?? 0).toLocaleString()}</b> {t("ext.tokens_7d")}
        </span>
      </Show>
      <span class="src">
        <Show when={isRepo()} fallback={source(x())}>
          <a href={href("/code")}>{source(x())}</a>
        </Show>
      </span>
      <span class="use">
        <Show when={x().uses_7d} fallback="—">
          <b>{x().uses_7d}</b> {t("ext.uses")}
        </Show>
      </span>
      <Show when={props.onEdit}>
        <span class="xa">
          <button
            class="btn ghost icon sm"
            type="button"
            title={t("ext.edit")}
            onClick={() => props.onEdit?.()}
          >
            <Icon name="pencil" />
          </button>
          <Show when={props.onMove}>
            <button
              class="btn ghost icon sm"
              type="button"
              title={isRepo() ? t("ext.to_user") : t("ext.to_project")}
              onClick={() => props.onMove?.()}
            >
              <Icon name={isRepo() ? "up" : "down"} />
            </button>
          </Show>
        </span>
      </Show>
      <button
        class="sw-btn"
        type="button"
        aria-pressed={x().enabled}
        title={project() ? t("ext.active_here") : t("ext.active_everywhere")}
        onClick={() => props.onToggle(!x().enabled)}
      >
        <span class="sw" />
      </button>
    </div>
  );
}

export default function ExtensionsPage() {
  const [data, { mutate, refetch }] = createResource(
    () => ({ p: project(), seen: skillsSeen() }),
    (q) => load(q.p),
  );
  const [editing, setEditing] = createSignal<{ name: string | null } | null>(null);
  const [installing, setInstalling] = createSignal(false);
  const move = async (x: Extension) => {
    const toProject = x.scope === "user";
    const copy = t("ext.copy");
    const choice = await ask(toProject ? t("ext.to_project") : t("ext.to_user"), {
      choices: [copy, t("ext.move")],
    });
    if (!choice) return;
    const keep = choice === copy;
    const done = await run({
      cmd: "move_skill",
      name: x.name,
      project: project(),
      to_project: toProject,
      keep,
    });
    if (!done.ok) return toast(done.text || t("ext.move_failed"));
    toast(t(keep ? "ext.copied" : "ext.moved", { name: x.name }));
    void refetch();
  };
  const [mcp, { refetch: refetchMcp }] = createResource(loadMcp);
  const timer = setInterval(() => void refetchMcp(), 3000);
  onCleanup(() => clearInterval(timer));
  const restart = (name: string) => {
    void http(`/api/v1/mcp/${encodeURIComponent(name)}/connect`, { method: "POST" }).then(() => refetchMcp());
  };
  const [query, setQuery] = createSignal("");
  const items = () => data()?.items ?? [];
  const found = (x: Extension) => {
    const q = query().trim().toLowerCase();
    return !q || x.name.toLowerCase().includes(q) || x.description.toLowerCase().includes(q);
  };
  const repoCount = createMemo(() => items().filter((x) => !!project() && x.scope === project()).length);
  const toggle = (x: Extension, on: boolean) => {
    mutate((d) => (d ? { ...d, items: d.items.map((y) => (y === x ? { ...y, enabled: on } : y)) } : d));
    void send({ cmd: "set_extension", name: x.name, project: project() || null, enabled: on });
    toast(
      on
        ? t("ext.on", {
            name: x.name,
            where: project() ? t("ext.in", { p: project() }) : t("ext.everywhere"),
          })
        : t("ext.off", {
            name: x.name,
            where: project() ? t("ext.in", { p: project() }) : t("ext.everywhere"),
          }),
      {
        undo: () => toggle({ ...x, enabled: on }, !on),
      },
    );
  };
  return (
    <main class="page pg-extensions">
      <header class="page-head">
        <div>
          <h1>{t("nav.extensions")}</h1>
          <p>
            {project()
              ? t("ext.sub_project", { n: items().length, repo: repoCount() })
              : t("ext.sub_global", { n: items().length })}
          </p>
        </div>
        <div class="actions">
          <button class="btn" type="button" onClick={() => setInstalling(true)}>
            {t("ext.install")}
          </button>
          <button class="btn primary" type="button" onClick={() => setEditing({ name: null })}>
            {t("ext.skill_new")}
          </button>
        </div>
      </header>
      <input
        class="input"
        type="search"
        placeholder={t("ext.search")}
        aria-label={t("ext.search")}
        value={query()}
        onInput={(e) => setQuery(e.currentTarget.value)}
      />
      <Show when={data.error}>
        <ErrorCard what={t("ext.what")} retry={() => void refetch()} />
      </Show>
      <Show when={mcp.error}>
        <ErrorCard what={t("ext.what_mcp")} retry={() => void refetchMcp()} />
      </Show>
      <Show when={data()?.suggestion}>
        {(s) => (
          <div class="sugg">
            <Icon name="wand" />
            <span>
              <b>{s().title}</b>
              <small>{s().detail}</small>
            </span>
            <button class="btn sm" type="button" onClick={() => toast(t("ext.hook_added"))}>
              {t("ext.create_hook")}
            </button>
          </div>
        )}
      </Show>
      <div>
        <For each={SECTIONS}>
          {(sec, i) => {
            const xs = () => items().filter((x) => x.kind === sec.kind && found(x));
            const section = (
              <Show when={xs().length > 0}>
                <section class="sec">
                  <div class="sec-h">
                    <b>{t(sec.title)}</b>
                    <span class="muted">{xs().length}</span>
                    <small>{t(sec.hint)}</small>
                  </div>
                  <div class="list">
                    <For each={xs()}>
                      {(x) => (
                        <Row
                          x={x}
                          prefix={sec.prefix}
                          onToggle={(on) => toggle(x, on)}
                          mcp={sec.kind === "mcp" ? mcp()?.[x.name] : undefined}
                          onRestart={() => restart(x.name)}
                          onEdit={sec.kind === "skill" ? () => setEditing({ name: x.name }) : undefined}
                          onMove={
                            sec.kind === "skill" && project() && !x.scope.startsWith("plugin:")
                              ? () => void move(x)
                              : undefined
                          }
                        />
                      )}
                    </For>
                  </div>
                </section>
              </Show>
            );
            return i() === 0 ? section : <Lazy height={160}>{section}</Lazy>;
          }}
        </For>
      </div>
      <Show when={editing()}>
        {(e) => (
          <SkillEditor
            name={e().name}
            project={project()}
            onClose={() => setEditing(null)}
            onSaved={() => void refetch()}
          />
        )}
      </Show>
      <Show when={installing()}>
        <SkillInstall
          project={project()}
          onClose={() => setInstalling(false)}
          onInstalled={() => void refetch()}
        />
      </Show>
    </main>
  );
}

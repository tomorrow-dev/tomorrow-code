import { createResource, For, type JSX, onCleanup, onMount, Show } from "solid-js";
import { send } from "../../data";
import type { Effort } from "../../gen/Effort";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { SkillShown } from "../../gen/SkillShown";
import { t } from "../../i18n";
import { modelPick, modelRows } from "../../models";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { type McpServer, mcpAction, mcpRows, skillRows } from "./context";

function Sheet(props: { title: string; onClose: () => void; children: JSX.Element }) {
  const keys = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));
  return (
    <div class="sheet-scrim">
      <div class="sheet" role="dialog" aria-label={props.title}>
        <div class="sheet-head">
          <code>{props.title}</code>
          <button
            class="btn ghost icon"
            type="button"
            title={t("session.close_preview")}
            onClick={props.onClose}
          >
            <Icon name="x" />
          </button>
        </div>
        {props.children}
      </div>
    </div>
  );
}

/** `/model`: the models of the provider, each with the efforts it takes, in one list. */
export function ModelSheet(props: { d: SessionDetail; onClose: () => void }) {
  const current = () => props.d.head.model;
  const pick = async (name: string, effort: Effort | "auto" | null) => {
    for (const command of modelPick(props.d.head.id, current(), name, effort)) await send(command);
    toast(t("session.t.model", { model: effort ? `${name} · ${effort}` : name }));
    props.onClose();
  };
  return (
    <Sheet title={t("session.model.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For each={modelRows(props.d.models, current())}>
          {(m) => (
            <li aria-current={m.name === current() ? "true" : undefined}>
              <button class="btn ghost" type="button" onClick={() => void pick(m.name, null)}>
                {m.name}
              </button>
              <Show when={m.efforts.length}>
                <span class="seg sm" role="group" aria-label={t("session.pill.effort")}>
                  <For each={["auto", ...m.efforts] as (Effort | "auto")[]}>
                    {(e) => (
                      <button type="button" onClick={() => void pick(m.name, e)}>
                        {e}
                      </button>
                    )}
                  </For>
                </span>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <div class="muted" style="padding:8px 16px">
        {props.d.head.account}
      </div>
    </Sheet>
  );
}

const SHOWN: SkillShown[] = ["on", "name_only", "user_invocable_only", "off"];

/** `/skills`: the skills of the session, their source and cost, and how each is shown. */
export function SkillsSheet(props: { d: SessionDetail; onClose: () => void }) {
  const show = (name: string, shown: SkillShown) =>
    void send({ cmd: "session", session: props.d.head.id, command: { type: "skill_shown", name, shown } });
  return (
    <Sheet title={t("session.skills.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For each={skillRows(props.d.commands)} fallback={<li class="muted">{t("session.skills.none")}</li>}>
          {(s) => (
            <li>
              <code>/{s.name}</code>
              <span class="muted">
                {s.source ?? ""} · {s.tokens ?? 0} tok
              </span>
              <select
                aria-label={s.name}
                value={s.shown ?? "on"}
                disabled={s.kind === "plugin"}
                onChange={(e) => show(s.name, e.currentTarget.value as SkillShown)}
              >
                <For each={SHOWN}>{(v) => <option value={v}>{v.replaceAll("_", "-")}</option>}</For>
              </select>
            </li>
          )}
        </For>
      </ul>
    </Sheet>
  );
}

async function loadMcp(): Promise<McpServer[]> {
  const res = await fetch("/api/v1/mcp").catch(() => null);
  return res?.ok ? ((await res.json()) as McpServer[]) : [];
}

/** `/mcp`: the MCP servers of the daemon, their state, and a restart or a cut for each. */
export function McpSheet(props: { onClose: () => void }) {
  const [servers, { refetch }] = createResource(loadMcp);
  const act = async (s: McpServer) => {
    const action = mcpAction(s);
    const res = await fetch(`/api/v1/mcp/${encodeURIComponent(s.name)}/${action}`, { method: "POST" }).catch(
      () => null,
    );
    if (!res?.ok) toast(t("session.mcp.failed", { name: s.name }));
    void refetch();
  };
  return (
    <Sheet title={t("session.mcp.title")} onClose={props.onClose}>
      <ul class="pick-list">
        <For each={mcpRows(servers() ?? [])} fallback={<li class="muted">{t("session.mcp.none")}</li>}>
          {(s) => (
            <li>
              <code>{s.name}</code>
              <span class="muted" title={s.error}>
                {s.scope ? `${s.scope} · ` : ""}
                {s.restarting ? `${s.status} (${s.restarting.attempt})` : s.status}
              </span>
              <button class="btn ghost" type="button" onClick={() => void act(s)}>
                {t(mcpAction(s) === "connect" ? "session.mcp.restart" : "session.mcp.disable")}
              </button>
            </li>
          )}
        </For>
      </ul>
    </Sheet>
  );
}

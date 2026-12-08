import { createMemo, createSignal, For, Show } from "solid-js";
import { send, state } from "../../data";
import { ago, projectName, ticketRef } from "../../format";
import type { SessionState } from "../../gen/SessionState";
import type { Ticket } from "../../gen/Ticket";
import type { Key } from "../../i18n";
import { t } from "../../i18n";
import { Lazy } from "../../lazy";
import { createResource } from "../../resource";
import { Code } from "../../rich";
import { href, project } from "../../router";
import { inScope } from "../../shell/scope";
import { toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
import { NoSource } from "../shared/NoSource";
import { TicketRepos } from "../shared/TicketRepos";
import "./tickets.css";
import { getJson } from "../../net";

const PAGE = 25;
const ST: Record<SessionState, string> = {
  waiting: "att",
  working: "run",
  queued: "wait",
  paused: "pause",
  idle: "idle",
  done: "ok",
  failed: "bad",
};
const GROUPS: { state: SessionState; label: Key }[] = [
  { state: "waiting", label: "tickets.g.att" },
  { state: "working", label: "tickets.g.run" },
  { state: "paused", label: "tickets.g.pause" },
  { state: "queued", label: "tickets.g.todo" },
  { state: "done", label: "tickets.g.ok" },
];
const short = (name: string) => name.split(" :")[0]?.split(" (")[0] ?? name;

const load = (): Promise<Ticket[]> => getJson("/api/tickets");

/** The name of the objective `id` (`<project>#<name>`). */
const goalName = (id: string, project: string) =>
  id.startsWith(`${project}#`) ? id.slice(project.length + 1) : id;

/** The reordering of a group by dragging, when it has one. */
type Drag = { start: (id: string) => void; drop: (id: string) => void };

function Row(props: { tk: Ticket; onChange: () => void; drag?: Drag }) {
  const tk = () => props.tk;
  const p = () => state.projects.find((x) => x.id === tk().project);
  const session = () => state.sessions.find((s) => s.id === tk().session);
  const [editing, setEditing] = createSignal(false);
  const goals = () => state.objectives.filter((o) => o.project === tk().project);
  const edit = async (title: string | null, objective: string | null, done: boolean | null) => {
    setEditing(false);
    if (await send({ cmd: "update_ticket", ticket: tk().id, title, done, objective })) props.onChange();
  };
  return (
    <div
      class="tr"
      draggable={!!props.drag && !editing()}
      onDragStart={(e) => {
        e.dataTransfer?.setData("text/plain", tk().id);
        props.drag?.start(tk().id);
      }}
      onDragOver={(e) => props.drag && e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        props.drag?.drop(tk().id);
      }}
    >
      <span class={`st ${ST[tk().state]}`} />
      <span class="id" title={tk().source}>
        {ticketRef(tk().id)}
      </span>
      <span class="tx">
        <Show
          when={editing()}
          fallback={
            <b onDblClick={() => setEditing(true)} title={t("tickets.edit_hint")}>
              <Code text={tk().title} />
            </b>
          }
        >
          <span class="edit">
            <input
              class="input"
              aria-label={t("tickets.title")}
              value={tk().title}
              ref={(el) => queueMicrotask(() => el.focus())}
              onKeyDown={(e) => {
                if (e.key === "Escape") setEditing(false);
                const title = e.currentTarget.value.trim();
                if (e.key === "Enter" && title) void edit(title === tk().title ? null : title, null, null);
              }}
            />
            <select
              class="select"
              aria-label={t("tickets.goal")}
              value={tk().objective ?? ""}
              onChange={(e) => void edit(null, goalName(e.currentTarget.value, tk().project), null)}
            >
              <option value="">{t("tickets.no_goal")}</option>
              <For each={goals()}>{(o) => <option value={o.id}>{short(o.name)}</option>}</For>
            </select>
          </span>
        </Show>
        <small>
          <Show when={!project()}>
            <span class={`pdot p${p()?.color ?? 0}`} />
            {projectName(tk().project)}
          </Show>
          <TicketRepos tk={tk()} choose onChange={props.onChange} />
        </small>
      </span>
      <span class="act">
        <Show when={tk().state === "queued" && !tk().mine}>
          <button
            class="btn sm"
            type="button"
            onClick={() => {
              void send({ cmd: "give_to_agent", ticket: tk().id });
              toast(t("tickets.given", { id: tk().id }), { undo: () => toast(t("tickets.undone")) });
            }}
          >
            {t("tickets.give")}
          </button>
          <button class="btn sm ghost on-hover" type="button" onClick={() => void edit(null, null, true)}>
            {t("tickets.done")}
          </button>
        </Show>
        <Show when={session()}>
          <a class="btn sm ghost" href={href(`/session?s=${tk().session}`)}>
            {t("tickets.session")}
          </a>
        </Show>
        <Show when={tk().state === "waiting" && !session()}>
          <a class="btn sm primary" href={href("/")}>
            {t("tickets.decide")}
          </a>
        </Show>
      </span>
    </div>
  );
}

function Group(props: {
  label: Key;
  items: Ticket[];
  onChange: () => void;
  reorder?: (ids: string[], adopt?: { id: string; objective: string | null }) => void;
}) {
  const [shown, setShown] = createSignal(PAGE);
  let dragged = "";
  const drag = (): Drag | undefined => {
    const reorder = props.reorder;
    if (!reorder) return undefined;
    return {
      start: (id) => {
        dragged = id;
      },
      drop: (id) => {
        if (!dragged || dragged === id) return;
        const from = props.items.find((tk) => tk.id === dragged);
        const onto = props.items.find((tk) => tk.id === id);
        const ids = props.items.map((tk) => tk.id).filter((x) => x !== dragged);
        ids.splice(ids.indexOf(id), 0, dragged);
        const adopt =
          from && onto && from.objective !== onto.objective
            ? { id: dragged, objective: onto.objective }
            : undefined;
        dragged = "";
        reorder(ids, adopt);
      },
    };
  };
  return (
    <>
      <div class="grp-h">
        <b>{t(props.label)}</b>
        <span class="muted">{props.items.length}</span>
      </div>
      <div class="list">
        <For each={props.items.slice(0, shown())}>
          {(tk) => <Row tk={tk} onChange={props.onChange} drag={drag()} />}
        </For>
        <Show when={props.items.length > shown()}>
          <button class="more-rows" type="button" onClick={() => setShown(shown() + PAGE)}>
            {t("tickets.more", { n: props.items.length - shown() })}
          </button>
        </Show>
      </div>
    </>
  );
}

export default function Tickets() {
  const [all, { refetch }] = createResource(load);
  const [q, setQ] = createSignal("");
  const [goal, setGoal] = createSignal("");
  const [who, setWho] = createSignal<"all" | "agent" | "me">("all");
  const scoped = () => state.projects.find((p) => p.id === project());
  const projects = () => state.projects.filter((p) => inScope(p.id));
  const [adding, setAdding] = createSignal(false);
  /** Where a new ticket goes: the project in scope, else the first one. */
  const target = () => scoped() ?? projects()[0];
  const create = async (title: string) => {
    const p = target();
    if (!p) return;
    const objective = goal() ? goalName(goal(), p.id) : null;
    if (await send({ cmd: "create_ticket", project: p.id, title, objective })) {
      toast(
        t(
          p.ticket_source === "github_issues"
            ? "tickets.new_github"
            : p.ticket_source === "backlog_file"
              ? "tickets.new_file"
              : "tickets.new_tracker",
        ),
      );
      void refetch();
    }
  };
  /** Drag-and-drop in « À faire » orders the tickets of the project in scope. */
  const reorder = async (ids: string[], adopt?: { id: string; objective: string | null }) => {
    const p = scoped();
    if (p && adopt) {
      await send({
        cmd: "update_ticket",
        ticket: adopt.id,
        title: null,
        done: null,
        objective: adopt.objective ? goalName(adopt.objective, p.id) : "",
      });
    }
    if (p && (await send({ cmd: "reorder_tickets", project: p.id, tickets: ids }))) void refetch();
  };
  const visible = createMemo(() =>
    (all() ?? []).filter((tk) => {
      const needle = q().trim().toLowerCase();
      return (
        inScope(tk.project) &&
        (!needle || `${tk.id} ${tk.title} ${tk.labels.join(" ")}`.toLowerCase().includes(needle)) &&
        (!goal() || tk.objective === goal()) &&
        (who() === "all" || (who() === "me" ? tk.mine : !tk.mine))
      );
    }),
  );
  /** Where the tickets come from, in the title of « Synchroniser » rather than over the list. */
  const sources = () =>
    projects()
      .filter((p) => p.ticket_source !== "none")
      .map((p) =>
        p.github
          ? `${p.repo} · Issues · ${t("tickets.synced_ago", { when: ago(p.synced_at ?? 0) })}`
          : `${projectName(p.id)} · ${p.backlog_file ?? "docs/backlog.md"}`,
      )
      .join("\n");

  return (
    <main class="page pg-tickets">
      <header class="page-head">
        <div>
          <h1>{t("nav.tickets")}</h1>
        </div>
        <div class="actions">
          <button
            class="btn"
            type="button"
            title={sources()}
            onClick={() => {
              void send({ cmd: "sync_tickets", project: project() || null });
              toast(t("tickets.synced"));
            }}
          >
            {t("tickets.sync")}
          </button>
          <button class="btn primary" type="button" disabled={!target()} onClick={() => setAdding(true)}>
            {t("tickets.new")}
          </button>
        </div>
      </header>
      <Show when={all.error}>
        <ErrorCard what={t("tickets.what")} retry={() => void refetch()} />
      </Show>
      <Show when={adding()}>
        <div class="bar-f">
          <input
            class="input new-tk"
            aria-label={t("tickets.new")}
            placeholder={t("tickets.new_ph", { project: projectName(target()?.id ?? "") })}
            ref={(el) => queueMicrotask(() => el.focus())}
            onBlur={() => setAdding(false)}
            onKeyDown={(e) => {
              if (e.key === "Escape") setAdding(false);
              const title = e.currentTarget.value.trim();
              if (e.key === "Enter" && title) {
                e.currentTarget.value = "";
                void create(title);
              }
            }}
          />
        </div>
      </Show>

      <Show
        when={scoped()?.ticket_source !== "none"}
        fallback={<NoSource project={scoped() as NonNullable<ReturnType<typeof scoped>>} />}
      >
        <div class="bar-f">
          <input
            class="input"
            type="search"
            placeholder={t("tickets.filter_ph")}
            aria-label={t("tickets.filter")}
            value={q()}
            onInput={(e) => setQ(e.currentTarget.value)}
          />
          <select
            class="select"
            aria-label={t("tickets.goal")}
            value={goal()}
            onChange={(e) => setGoal(e.currentTarget.value)}
          >
            <option value="">{t("tickets.all_goals")}</option>
            <For each={state.objectives.filter((o) => inScope(o.project))}>
              {(o) => <option value={o.id}>{short(o.name)}</option>}
            </For>
          </select>
          <span class="sp" />
          <div class="chips" role="group" aria-label={t("tickets.who")}>
            <button class="chip" type="button" aria-pressed={who() === "all"} onClick={() => setWho("all")}>
              {t("tickets.w.all")}
            </button>
            <button
              class="chip"
              type="button"
              aria-pressed={who() === "agent"}
              onClick={() => setWho("agent")}
            >
              {t("tickets.w.agents")}
            </button>
            <button class="chip" type="button" aria-pressed={who() === "me"} onClick={() => setWho("me")}>
              {t("tickets.w.me")}
            </button>
          </div>
        </div>
        <div>
          <For each={GROUPS}>
            {(g, gi) => {
              const items = () => visible().filter((tk) => tk.state === g.state);
              return (
                <Show when={items().length > 0}>
                  <Show
                    when={gi() >= 2}
                    fallback={
                      <Group
                        label={g.label}
                        items={items()}
                        onChange={refetch}
                        reorder={g.state === "queued" && scoped() ? reorder : undefined}
                      />
                    }
                  >
                    <Lazy height={Math.min(items().length, PAGE) * 56 + 60}>
                      <Group
                        label={g.label}
                        items={items()}
                        onChange={refetch}
                        reorder={g.state === "queued" && scoped() ? reorder : undefined}
                      />
                    </Lazy>
                  </Show>
                </Show>
              );
            }}
          </For>
          <Show when={visible().length === 0 && !all.loading}>
            <div class="card empty">
              <b>{t("tickets.none")}</b>
              {t("tickets.none_hint")}
            </div>
          </Show>
        </div>
      </Show>
    </main>
  );
}

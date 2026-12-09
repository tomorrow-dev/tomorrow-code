import { createEffect, createSignal, For, onCleanup, Show } from "solid-js";
import { send, state } from "../../data";
import { projectName } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { ProposedSkill } from "../../gen/ProposedSkill";
import { type Key, t } from "../../i18n";
import { createResource } from "../../resource";
import { navigate, project } from "../../router";
import { inScope } from "../../shell/scope";
import { toast } from "../../ui";
import { Badge } from "../../ui/Badge";
import { ErrorCard } from "../../ui/ErrorCard";
import { Progress } from "../../ui/Progress";
import { Skeleton, SkeletonWord } from "../../ui/Skeleton";
import { EmptyBig } from "../shared/EmptyBig";
import { backlogStamp, loadBacklog } from "./backlog";
import "./backlog.css";

interface Column {
  id: string;
  label: Key;
  /** The statuses shown, in this order; the first is the one a card dropped here takes. */
  statuses: BacklogStatus[];
}

const COLUMNS: Column[] = [
  { id: "proposed", label: "kb.proposed", statuses: ["proposed"] },
  { id: "todo", label: "kb.todo", statuses: ["todo"] },
  { id: "doing", label: "kb.doing", statuses: ["doing", "blocked"] },
  { id: "done", label: "kb.done", statuses: ["test", "done"] },
];
const column = (status: BacklogStatus) => COLUMNS.find((c) => c.statuses.includes(status)) as Column;
const BADGE = { doing: "run", blocked: "block", test: "test", done: "done" } as const;
const MOVE_PX = 5;
const EDGE_PX = 40;

interface Drag {
  id: string;
  x: number;
  y: number;
  width: number;
  /** Where the pointer holds the card. */
  dx: number;
  dy: number;
}
interface Over {
  col: string;
  /** The card the dragged one lands before; none: at the end. */
  before: string | null;
}

const SHOTS = [
  { id: "before", label: "kb.before" },
  { id: "after", label: "kb.after" },
] as const;

function Card(props: {
  item: BacklogItem;
  milestone?: string;
  dragging?: boolean;
  marked?: boolean;
  onUndo?: (item: BacklogItem) => void;
}) {
  const item = () => props.item;
  const proven = () => item().criteria.filter((c) => c.proof !== null).length;
  const badge = () => BADGE[item().status as keyof typeof BADGE];
  return (
    <div class="kb-card" classList={{ dragging: props.dragging, marked: props.marked }} data-id={item().id}>
      <span class="grip" role="img" aria-label={t("kb.grip", { title: item().title })} />
      <b class="kb-title">{item().title}</b>
      <div class="kb-meta">
        <Show
          when={badge()}
          fallback={<span class="st">{t(item().status === "proposed" ? "kb.proposed" : "kb.todo")}</span>}
        >
          {(s) => <Badge status={s()} />}
        </Show>
        <span class="muted">{item().assignee === "agent" ? t("kb.agent") : t("kb.you")}</span>
        <Show when={props.milestone}>
          <span class="kb-ms">{props.milestone}</span>
        </Show>
      </div>
      <Show when={!project()}>
        <small class="muted kb-proj">
          <span class={`pdot p${state.projects.find((p) => p.id === item().project)?.color ?? 0}`} />
          {projectName(item().project)}
        </small>
      </Show>
      <Show when={item().status === "done" && item().links.some((l) => l.kind === "pr")}>
        <button class="btn sm ghost" type="button" onClick={() => void props.onUndo?.(item())}>
          {t("kb.undo_delivery")}
        </button>
      </Show>
      <Show when={item().links.find((l) => l.kind === "preview")}>
        {(l) => (
          <a class="kb-link" href={l().url} target="_blank" rel="noreferrer">
            {t("kb.preview")}
          </a>
        )}
      </Show>
      <Show when={item().proof}>
        {(proof) => (
          <details class="kb-proof">
            <summary>{t("kb.proof")}</summary>
            <Show when={proof().summary}>
              <p>{proof().summary}</p>
            </Show>
            <Show when={proof().link}>
              {(link) => (
                <a class="kb-link" href={link()} target="_blank" rel="noreferrer">
                  {t("kb.test")}
                </a>
              )}
            </Show>
            <div class="kb-shots">
              <For each={SHOTS.filter((s) => proof()[s.id])}>
                {(shot) => (
                  <figure>
                    <img
                      loading="lazy"
                      alt={t(shot.label)}
                      src={`/api/backlog/proof?p=${encodeURIComponent(item().project)}&id=${encodeURIComponent(item().id)}&shot=${shot.id}`}
                    />
                    <figcaption class="muted">{t(shot.label)}</figcaption>
                  </figure>
                )}
              </For>
            </div>
          </details>
        )}
      </Show>
      <Show when={item().criteria.length > 0}>
        <Progress
          pct={(proven() / item().criteria.length) * 100}
          status={proven() === item().criteria.length ? "done" : "run"}
          label={`${t("kb.criteria")} ${t("kb.proven", { done: proven(), total: item().criteria.length })}`}
        />
      </Show>
    </div>
  );
}

function Skeletons() {
  return (
    <div class="kb-board" aria-busy="true">
      <SkeletonWord />
      <For each={COLUMNS}>
        {() => (
          <section class="kb-col">
            <div class="kb-head">
              <Skeleton width="40%" />
            </div>
            <For each={[0, 1]}>{() => <Skeleton height="88px" />}</For>
          </section>
        )}
      </For>
    </div>
  );
}

export default function Kanban() {
  const [data, { refetch }] = createResource(() => ({ p: project(), v: backlogStamp() }), loadBacklog, {
    initialValue: null,
  });
  const [items, setItems] = createSignal<BacklogItem[]>([]);
  createEffect(() => {
    const d = data();
    if (d && d !== "error") setItems(d.items.filter((i) => inScope(i.project)));
  });
  const milestones = () => {
    const d = data();
    return d && d !== "error" ? d.milestones : [];
  };
  const milestoneOf = (i: BacklogItem) =>
    milestones().find((m) => m.id === i.milestone && m.project === i.project)?.title;
  const cards = (col: Column) => col.statuses.flatMap((s) => items().filter((i) => i.status === s));

  const [drag, setDrag] = createSignal<Drag | null>(null);
  const [over, setOver] = createSignal<Over | null>(null);
  let board: HTMLDivElement | undefined;

  /** Where the pointer is over the board: the column and the card it would land before. */
  const hit = (x: number, y: number, id: string): Over | null => {
    const col = document.elementFromPoint(x, y)?.closest<HTMLElement>(".kb-col");
    if (!col?.dataset.col) return null;
    const cards = [...col.querySelectorAll<HTMLElement>(".kb-card[data-id]")].filter(
      (c) => c.dataset.id !== id,
    );
    const next = cards.find((c) => {
      const r = c.getBoundingClientRect();
      return y < r.top + r.height / 2;
    });
    return { col: col.dataset.col, before: next?.dataset.id ?? null };
  };

  const place = async (item: BacklogItem, to: Over) => {
    const before = items();
    const target = COLUMNS.find((c) => c.id === to.col) as Column;
    const status = column(item.status) === target ? item.status : (target.statuses[0] as BacklogStatus);
    const list = cards(target).filter((i) => i.id !== item.id);
    const at = to.before === null ? list.length : list.findIndex((i) => i.id === to.before);
    if (status === item.status && at === cards(target).findIndex((i) => i.id === item.id)) return;
    const mine = (i: BacklogItem) => i.project === item.project;
    /** The neighbour of the same project the move names: the one it goes before, else the one it goes after. */
    const named = (prev?: BacklogItem, next?: BacklogItem) => ({
      before: next?.id ?? null,
      after: next ? null : (prev?.id ?? null),
    });
    const next = list.slice(at).find(mine);
    const prev = list.slice(0, at).reverse().find(mine);
    const own = before.filter(mine);
    const was = own.findIndex((i) => i.id === item.id);
    const back = named(own[was - 1], own[was + 1]);
    const where = named(prev, next);
    const out = before.filter((i) => i.id !== item.id);
    const anchor = out.findIndex((i) => i.id === (next ?? prev)?.id);
    out.splice(anchor < 0 ? before.indexOf(item) : anchor + (next ? 0 : 1), 0, { ...item, status });
    setItems(out);

    const sync = async (
      st: BacklogStatus,
      changed: boolean,
      to: { before: string | null; after: string | null },
    ) => {
      if (changed) await send({ cmd: "backlog_set_status", id: item.id, status: st });
      if (to.before || to.after) await send({ cmd: "backlog_move", id: item.id, ...to });
      await refetch();
    };
    void sync(status, status !== item.status, where);
    toast(
      status === item.status
        ? t("kb.reordered", { title: item.title })
        : t("kb.moved", { title: item.title, col: t(target.label) }),
      {
        undo: () => {
          setItems(before);
          void sync(item.status, status !== item.status, back).then(() => toast(t("kb.undone")));
        },
      },
    );
  };

  const skills = () => {
    const d = data();
    return d && d !== "error" ? d.skills.filter((s) => inScope(s.project)) : [];
  };
  const decide = async (skill: ProposedSkill, keep: boolean) => {
    const ok = await send({
      cmd: keep ? "keep_skill" : "discard_skill",
      project: skill.project,
      name: skill.name,
    });
    if (ok) toast(t(keep ? "kb.kept" : "kb.discarded", { name: skill.name }));
    await refetch();
  };

  const undoDelivery = async (item: BacklogItem) => {
    if (await send({ cmd: "backlog_undo", id: item.id })) toast(t("kb.undone"));
    await refetch();
  };

  let stop: (() => void) | undefined;
  onCleanup(() => stop?.());
  const onPointerDown = (e: PointerEvent) => {
    const el = (e.target as Element).closest<HTMLElement>(".kb-card[data-id]");
    if (!el || e.button !== 0) return;
    if (e.pointerType === "touch" && !(e.target as Element).closest(".grip")) return;
    const item = items().find((i) => i.id === el.dataset.id);
    if (!item) return;
    const box = el.getBoundingClientRect();
    const sx = e.clientX;
    const sy = e.clientY;
    let started = false;
    const move = (m: PointerEvent) => {
      if (!started) {
        if (Math.hypot(m.clientX - sx, m.clientY - sy) < MOVE_PX) return;
        started = true;
        document.body.classList.add("kb-dragging");
      }
      setDrag({
        id: item.id,
        x: m.clientX,
        y: m.clientY,
        width: box.width,
        dx: sx - box.left,
        dy: sy - box.top,
      });
      setOver(hit(m.clientX, m.clientY, item.id));
      if (board) {
        const r = board.getBoundingClientRect();
        if (m.clientX < r.left + EDGE_PX) board.scrollLeft -= 14;
        else if (m.clientX > r.right - EDGE_PX) board.scrollLeft += 14;
      }
    };
    const end = (u: PointerEvent) => {
      const to = started && u.type === "pointerup" ? hit(u.clientX, u.clientY, item.id) : null;
      stop?.();
      if (to) void place(item, to);
    };
    stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      document.body.classList.remove("kb-dragging");
      setDrag(null);
      setOver(null);
      stop = undefined;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  };

  return (
    <main class="page pg-backlog">
      <header class="page-head">
        <div>
          <h1>{t("nav.kanban")}</h1>
        </div>
      </header>
      <Show when={data() !== null} fallback={<Skeletons />}>
        <Show
          when={data() !== "error"}
          fallback={<ErrorCard what={t("kb.what")} retry={() => void refetch()} />}
        >
          <Show when={skills().length > 0}>
            <section class="kb-skills" aria-label={t("kb.skills")}>
              <b>{t("kb.skills")}</b>
              <For each={skills()}>
                {(skill) => (
                  <div class="kb-skill">
                    <span>
                      <b>{skill.name}</b> <span class="muted">{skill.description}</span>
                    </span>
                    <button class="btn sm" type="button" onClick={() => void decide(skill, true)}>
                      {t("kb.keep")}
                    </button>
                    <button class="btn sm ghost" type="button" onClick={() => void decide(skill, false)}>
                      {t("kb.discard")}
                    </button>
                  </div>
                )}
              </For>
            </section>
          </Show>
          <Show
            when={items().length > 0}
            fallback={
              <EmptyBig
                title={t("kb.none")}
                text={t("kb.none_hint")}
                actions={[{ label: t("kb.to_tickets"), run: () => navigate("/tickets") }]}
              />
            }
          >
            <div class="kb-board" ref={board} onPointerDown={onPointerDown}>
              <For each={COLUMNS}>
                {(col) => (
                  <section
                    class="kb-col"
                    data-col={col.id}
                    classList={{ target: over()?.col === col.id }}
                    aria-label={t(col.label)}
                  >
                    <div class="kb-head">
                      <b>{t(col.label)}</b>
                      <span class="muted">{cards(col).length}</span>
                    </div>
                    <For each={cards(col)}>
                      {(item) => (
                        <Card
                          item={item}
                          milestone={milestoneOf(item)}
                          dragging={drag()?.id === item.id}
                          marked={over()?.col === col.id && over()?.before === item.id}
                          onUndo={undoDelivery}
                        />
                      )}
                    </For>
                    <Show when={cards(col).length === 0}>
                      <div class="kb-empty muted">{t("kb.empty_col")}</div>
                    </Show>
                    <div
                      class="kb-end"
                      classList={{ marked: over()?.col === col.id && over()?.before === null }}
                    />
                  </section>
                )}
              </For>
            </div>
          </Show>
        </Show>
      </Show>
      <Show when={drag()}>
        {(d) => (
          <div
            class="kb-ghost"
            style={{
              width: `${d().width}px`,
              transform: `translate(${d().x - d().dx}px, ${d().y - d().dy}px)`,
            }}
          >
            <Card item={items().find((i) => i.id === d().id) as BacklogItem} />
          </div>
        )}
      </Show>
    </main>
  );
}

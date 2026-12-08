import { createEffect, createMemo, createRoot, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { send, state } from "../../data";
import {
  flashed,
  heldCount,
  isLeaving,
  queue,
  releaseHeld,
  resolve,
  SIMPLE_KINDS,
  setReading,
  settle,
  snooze,
} from "../../decisions";
import type { Decision } from "../../gen/Decision";
import type { DecisionKind } from "../../gen/DecisionKind";
import type { Key } from "../../i18n";
import { say, t } from "../../i18n";
import { Code } from "../../rich";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { openDecision, setOpenDecision } from "./openDecision";

const ROW = 61;
const TOP_DESKTOP = 7;
const TOP_PHONE = 5;
const BOUND_ROWS = 8;
const OVERSCAN = 4;
const LOTS: Record<string, [Key, Key]> = {
  permission: ["lot.permission", "lot.permission_do"],
  question: ["lot.question", "lot.question_do"],
  delivery: ["lot.delivery", "lot.delivery_do"],
  budget: ["lot.budget", "lot.budget_do"],
};

type FilterId = "all" | "outside" | DecisionKind;
const FILTERS: FilterId[] = ["all", "delivery", "permission", "question", "outside"];
const KIND_FILTER = (k: DecisionKind) => `queue.kind.${k}` as Key;
const matches = (f: FilterId, d: Decision) =>
  f === "all" || (f === "outside" ? d.outside_envelope : d.kind === f);

const projDot = (id: string | null) => {
  const p = state.projects.find((x) => x.id === id);
  return p ? <span class={`pdot p${p.color}`} /> : null;
};

const phoneQuery = matchMedia("(max-width: 640px)");
const [phone, setPhone] = createSignal(phoneQuery.matches);
phoneQuery.addEventListener("change", (e) => setPhone(e.matches));

export const [focus, setFocus] = createSignal(-1);
const [picked, setPicked] = createSignal<ReadonlySet<string>>(new Set());
const [anchor, setAnchor] = createSignal<string | null>(null);
const [expanded, setExpanded] = createSignal(false);
const [full, setFull] = createSignal(false);
const [filter, setFilter] = createSignal<FilterId>("all");
/** A memo of module state: it lives as long as the page, so it has a root of its own. */
const memo = <T,>(fn: () => T) => createRoot(() => createMemo(fn));

const filtered = memo(() => queue().filter((d) => matches(filter(), d)));
const counts = memo(
  () =>
    Object.fromEntries(FILTERS.map((f) => [f, queue().filter((d) => matches(f, d)).length])) as Record<
      FilterId,
      number
    >,
);
const topCount = () => (phone() ? TOP_PHONE : TOP_DESKTOP);
/** Questions and permissions of one project form a lot, shown under one line. */
const lotKey = (d: Decision) =>
  d.kind === "question" || d.kind === "permission" ? `${d.kind}\u0000${d.project ?? ""}` : null;
const lotSizes = memo(() => {
  const n = new Map<string, number>();
  for (const d of queue()) {
    const k = lotKey(d);
    if (k) n.set(k, (n.get(k) ?? 0) + 1);
  }
  return n;
});
const lotOf = (d: Decision) => {
  const k = lotKey(d);
  return k && (lotSizes().get(k) ?? 0) > 1 ? k : null;
};
/** The highest impact rows, those of a lot brought together under its first one. */
const top = memo(() => {
  const head = queue().slice(0, topCount());
  const out: Decision[] = [];
  const seen = new Set<string>();
  for (const d of head) {
    const k = lotOf(d);
    if (!k) out.push(d);
    else if (!seen.has(k)) {
      seen.add(k);
      out.push(...head.filter((x) => lotOf(x) === k));
    }
  }
  return out;
});
/** Rows shown in the compact list: all of them when a filter is on, otherwise the highest impact ones. */
const compact = memo(() => (filter() === "all" ? top() : filtered()));
const rest = memo(() => (filter() === "all" && !expanded() ? queue().slice(topCount()) : []));
/** Rows the keyboard walks through, in screen order. */
const visible = memo(() => (expanded() || filter() !== "all" ? filtered() : compact()));

const toggle = (id: string) =>
  setPicked((s) => {
    const next = new Set(s);
    if (!next.delete(id)) next.add(id);
    return next;
  });

function Row(props: { q: Decision; index: number; lotted?: boolean }) {
  const q = () => props.q;
  /** The recommended option of a question, otherwise the context. */
  const second = () => {
    const option = q().recommended;
    return option ? t("queue.recommended", { option: say(option) }) : q().context;
  };
  return (
    <div
      class="qr"
      classList={{
        lotted: !!props.lotted,
        sel: picked().has(q().id),
        focus: props.index === focus(),
        leaving: isLeaving(q().id),
        flash: flashed() === q().id,
      }}
      data-id={q().id}
      onClick={(e) => {
        const target = e.target as HTMLElement;
        if (target.closest(".lead")) {
          e.preventDefault();
          if (e.shiftKey && anchor()) rangeTo(q().id);
          else toggle(q().id);
          setAnchor(q().id);
        } else if (target.closest("[data-act]") && SIMPLE_KINDS.has(q().kind)) resolve([q()]);
        else setOpenDecision(q().id);
      }}
    >
      <span class="lead">
        <span class="st att" />
        <input class="ck" type="checkbox" checked={picked().has(q().id)} aria-label={t("queue.select")} />
      </span>
      <span class="tx">
        <b title={say(q().title)}>
          <Code text={say(q().title)} />
        </b>
        <small title={second()}>
          {projDot(q().project)}
          <span>{second()}</span>
        </small>
      </span>
      <button class="btn sm" type="button" data-act title={say(q().action)}>
        {say(q().action)}
      </button>
    </div>
  );
}

/** Selects every row between the anchor and the given one. */
function rangeTo(id: string): void {
  const list = visible();
  const a = list.findIndex((d) => d.id === anchor());
  const b = list.findIndex((d) => d.id === id);
  if (a < 0 || b < 0) {
    toggle(id);
    return;
  }
  const [from, to] = a < b ? [a, b] : [b, a];
  setPicked((s) => new Set([...s, ...list.slice(from, to + 1).map((d) => d.id)]));
}

/** Virtualized list: only the visible rows and a few more exist in the DOM, whatever the queue length. */
function VirtualList(props: { items: Decision[]; height: number; scroller?: (el: HTMLDivElement) => void }) {
  const [top, setTop] = createSignal(0);
  let el: HTMLDivElement | undefined;
  const total = () => props.items.length * ROW;
  const start = () => Math.max(0, Math.floor(top() / ROW) - OVERSCAN);
  const end = () => Math.min(props.items.length, Math.ceil((top() + props.height) / ROW) + OVERSCAN);
  const below = () => Math.max(0, props.items.length - Math.ceil((top() + props.height) / ROW));

  // The keyboard focus stays in view.
  createEffect(() => {
    const i = focus();
    if (!el || i < 0) return;
    const y = i * ROW;
    if (y < el.scrollTop) el.scrollTop = y;
    else if (y + ROW > el.scrollTop + props.height) el.scrollTop = y + ROW - props.height;
  });

  return (
    <div class="vlist-wrap">
      <div
        class="vlist"
        ref={(node) => {
          el = node;
          props.scroller?.(node);
        }}
        style={{ height: `${Math.min(total(), props.height)}px` }}
        onScroll={(e) => setTop(e.currentTarget.scrollTop)}
        tabindex="-1"
      >
        <div style={{ height: `${total()}px`, position: "relative" }}>
          <div style={{ transform: `translateY(${start() * ROW}px)` }}>
            <For each={props.items.slice(start(), end())}>
              {(q, i) => <Row q={q} index={start() + i()} />}
            </For>
          </div>
        </div>
      </div>
      <Show when={below() > 0}>
        <div class="vlist-more" aria-hidden="true">
          <span>{t("queue.more_below", { n: below() })}</span>
        </div>
      </Show>
    </div>
  );
}

/** The line over the rows of a lot: how many, which project, and a button to see them all. */
function LotHead(props: { q: Decision }) {
  const n = () => lotSizes().get(lotKey(props.q) ?? "") ?? 0;
  return (
    <div class="q-lot">
      <span class="st att" />
      <b>{t(props.q.kind === "question" ? "queue.lot.question" : "queue.lot.permission", { n: n() })}</b>
      <small>{props.q.project}</small>
      <button class="btn sm" type="button" onClick={() => setFilter(props.q.kind)}>
        {t("queue.lot.open")}
      </button>
    </div>
  );
}

function Chips() {
  return (
    <div class="q-chips" role="group" aria-label={t("queue.title")}>
      <For each={FILTERS}>
        {(f) => (
          <button
            type="button"
            class="chip"
            classList={{ on: filter() === f }}
            aria-pressed={filter() === f}
            disabled={counts()[f] === 0 && f !== "all"}
            onClick={() => setFilter(f)}
          >
            {t(`queue.filter.${f}` as Key)} <span class="num">{counts()[f]}</span>
          </button>
        )}
      </For>
    </div>
  );
}

/** One line under the visible rows: how many more, and a chip per kind with its grouped action. */
function Lots() {
  const lots = createMemo(() => {
    const groups = new Map<DecisionKind, Decision[]>();
    for (const d of rest()) groups.set(d.kind, [...(groups.get(d.kind) ?? []), d]);
    return [...groups.entries()].sort((a, b) => b[1].length - a[1].length);
  });
  const openAll = (kind?: DecisionKind) => {
    if (kind) setFilter(kind);
    if (phone()) setFull(true);
    else setExpanded(true);
  };
  return (
    <div class="lots-line">
      <b>{t("lots.more_short", { n: rest().length })}</b>
      <For each={lots()}>
        {([kind, list]) => {
          const L = LOTS[kind] ?? (["lot.other", "lot.other_do"] as [Key, Key]);
          return (
            <span class="lot-chip">
              <button class="lc-open" type="button" title={t(L[0])} onClick={() => openAll(kind)}>
                {t(KIND_FILTER(kind))} <span class="num">{list.length}</span>
              </button>
              <button
                class="lc-go"
                type="button"
                title={`${t(L[1])} ${list.length}`}
                aria-label={`${t(L[1])} ${list.length}`}
                onClick={() => resolve(list)}
              >
                <Icon name="check" />
              </button>
            </span>
          );
        }}
      </For>
      <button class="btn ghost sm" type="button" onClick={() => openAll()}>
        {t("lots.all")}
      </button>
    </div>
  );
}

export function Queue() {
  const [hover, setHover] = createSignal(false);
  // The queue is "being read" while the pointer is on it, a row has focus or a selection is in progress.
  createEffect(() => setReading(hover() || focus() >= 0 || picked().size > 0));

  const onKey = (e: KeyboardEvent) => {
    const el = e.target as HTMLElement;
    if (el.closest("input:not(.ck), textarea, select") || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "Escape") {
      if (full()) setFull(false);
      else if (openDecision()) setOpenDecision(null);
      else if (picked().size) setPicked(new Set<string>());
      return;
    }
    if (openDecision()) return;
    const list = visible();
    const current = list[focus()];
    if (e.key === "j" || e.key === "k") {
      e.preventDefault();
      setFocus((f) => Math.max(0, Math.min(list.length - 1, f + (e.key === "j" ? 1 : -1))));
    } else if (e.key === "Enter" && current) setOpenDecision(current.id);
    else if (e.key === "X" && current) {
      rangeTo(current.id);
    } else if (e.key === "x" && current) {
      toggle(current.id);
      setAnchor(current.id);
    } else if (e.key === "a" && current && current.kind !== "delivery") resolve([current]);
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));

  const boundedHeight = () => BOUND_ROWS * ROW;
  const bounded = () => (expanded() || filter() !== "all") && !phone();

  return (
    <>
      <Show when={queue().length > 0 || heldCount() > 0}>
        <section class="sec" aria-labelledby="h-q">
          <div class="sec-h">
            <h2 id="h-q">{t("queue.title")}</h2>
            <span class="n">{queue().length || ""}</span>
          </div>
          <Show when={expanded() || filter() !== "all" || full()}>
            <Chips />
          </Show>
          <Show when={heldCount() > 0}>
            <button class="new-pill" type="button" onClick={releaseHeld}>
              <Icon name="up" />
              {t("queue.new_n", { n: heldCount() })}
            </button>
          </Show>
          <div
            class="box"
            classList={{ selecting: picked().size > 0, virt: bounded() }}
            onPointerEnter={() => setHover(true)}
            onPointerLeave={() => setHover(false)}
          >
            <Show when={queue().length > 0}>
              <Show
                when={bounded()}
                fallback={
                  <For each={compact()}>
                    {(q, i) => {
                      const lot = () => filter() === "all" && lotOf(q);
                      return (
                        <>
                          <Show
                            when={lot() && (i() === 0 || lotOf(compact()[i() - 1] as Decision) !== lot())}
                          >
                            <LotHead q={q} />
                          </Show>
                          <Row q={q} index={i()} lotted={!!lot()} />
                        </>
                      );
                    }}
                  </For>
                }
              >
                <Show
                  when={filtered().length > 0}
                  fallback={
                    <div class="calm">
                      <span>{t("queue.filtered_none")}</span>
                    </div>
                  }
                >
                  <VirtualList items={filtered()} height={boundedHeight()} />
                </Show>
              </Show>
              <Show when={rest().length > 0}>
                <Lots />
              </Show>
              <Show when={expanded()}>
                <div class="lots-h">
                  <span />
                  <button
                    class="btn ghost sm"
                    type="button"
                    onClick={() => {
                      setExpanded(false);
                      setFilter("all");
                    }}
                  >
                    {t("queue.collapse")}
                  </button>
                </div>
              </Show>
            </Show>
          </div>
        </section>
      </Show>
      <Show when={full()}>
        <div class="drawer-scrim" onClick={(e) => e.target === e.currentTarget && setFull(false)}>
          <aside class="drawer full" role="dialog" aria-label={t("queue.full")}>
            <div class="dr-h">
              <b>{t("queue.full")}</b>
              <span class="n num">{queue().length}</span>
              <span class="sp" />
              <button
                class="btn ghost icon sm"
                type="button"
                title={t("queue.close")}
                onClick={() => setFull(false)}
              >
                <Icon name="x" />
              </button>
            </div>
            <Chips />
            <div class="dr-b full-list">
              <VirtualList items={filtered()} height={Math.max(240, innerHeight - 190)} />
            </div>
          </aside>
        </div>
      </Show>
    </>
  );
}

const selection = memo(() => queue().filter((d) => picked().has(d.id)));

/** Floating bar of the grouped actions, shown while decisions are selected. */
export function Bulk() {
  const run = (kind: "yes" | "later") => {
    const list = selection();
    setPicked(new Set<string>());
    if (kind === "yes")
      settle(list, t("bulk.accepted", { n: list.length }), (d) =>
        send({ cmd: "resolve_decision", id: d.id, choice: null, note: null, edited: null }),
      );
    else snooze(list);
  };
  return (
    <div class="bulk" role="toolbar" aria-label={t("bulk.aria")} hidden={picked().size === 0}>
      <b>{t("bulk.n", { n: picked().size })}</b>
      <button class="btn primary sm" type="button" onClick={() => run("yes")}>
        {t("bulk.yes")}
      </button>
      <button class="btn sm" type="button" onClick={() => run("later")}>
        {t("queue.later")}
      </button>
      <button class="btn ghost sm" type="button" onClick={() => setPicked(new Set<string>())}>
        {t("bulk.clear")}
      </button>
    </div>
  );
}

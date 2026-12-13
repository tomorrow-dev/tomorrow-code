import { createEffect, For, type JSX, on, onCleanup, onMount, Show } from "solid-js";
import { send, state } from "../../data";
import { mergeChecking } from "../../decisions";
import { fullDate, plainDate, projectName, when } from "../../format";
import type { BacklogColumn } from "../../gen/BacklogColumn";
import type { BacklogItem } from "../../gen/BacklogItem";
import { type Key, t } from "../../i18n";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Row } from "../../ui/Row";
import { Skeleton } from "../../ui/Skeleton";
import { plainText } from "../session/md";
import type { Pages } from "./backlog";
import { bumpBacklog } from "./backlog";
import { groupOf } from "./rows";
import { waitsFor } from "./story";

/** The date of a `YYYY-MM-DD` day, said short ("Dec 17"). */
export const dayLabel = (day: string): string => plainDate(Date.parse(`${day}T12:00:00`) / 1000);

export function Dot(props: { kind: string }) {
  return <i class={`wl-dot ${props.kind}`} aria-hidden="true" />;
}

const KIND: Record<BacklogItem["status"], { kind: string; label: Key }> = {
  proposed: { kind: "idea", label: "wk.idea" },
  framing: { kind: "idea", label: "wk.idea" },
  ready: { kind: "todo", label: "kb.todo" },
  todo: { kind: "todo", label: "kb.todo" },
  doing: { kind: "doing", label: "kb.doing" },
  test: { kind: "doing", label: "kb.doing" },
  blocked: { kind: "doing", label: "kb.doing" },
  done: { kind: "done", label: "kb.done" },
};

/** The state of an item as a circle: empty to do, half in progress, full done, dashed for an idea. */
export function StatusIcon(props: { item: BacklogItem }) {
  const k = () => KIND[props.item.status];
  return <i class={`wk-st ${k().kind}`} role="img" aria-label={t(k().label)} />;
}

/**
 * What the circle does not say, in the words of the groups of Work so that the board, the list and the phone say the
 * same: what it waits for, blocked, to review (done and proved only), an idea, your turn.
 */
export function ItemBadge(props: { item: BacklogItem; all?: BacklogItem[] }) {
  const badge = (): { tone: string; label: Key; vars?: Record<string, string>; whole?: string } | null => {
    const i = props.item;
    const waits = i.status === "todo" || i.status === "blocked" ? waitsFor(i, props.all ?? []) : [];
    if (waits.length > 0) {
      const what = waits.map(plainText);
      return { tone: "idea clip", label: "wl.waits", vars: { what: what[0] ?? "" }, whole: what.join(", ") };
    }
    const group = groupOf(i);
    if (group === "blocked") return { tone: "block", label: "wl.blocked" };
    if (group === "review") return { tone: "review", label: "wl.review" };
    if (group === "ideas") return { tone: "idea", label: "wk.idea" };
    if (group === "turn") return { tone: "you", label: "wl.turn" };
    return null;
  };
  return (
    <Show when={badge()}>
      {(b) => (
        <span
          class={`wk-badge ${b().tone}`}
          title={b().whole ? t(b().label, { what: b().whole ?? "" }) : undefined}
        >
          {t(b().label, b().vars)}
        </span>
      )}
    </Show>
  );
}

/** Thousands of tokens, short: `12k`, `1.2M`. */
export function kTokens(n: number): string {
  return n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : `${Math.round(n / 1e3)}k`;
}

/**
 * What the item cost against its framing estimate (spec 5 § 7): the tokens its agents reported, over
 * `budget_tokens`; red past the estimate. Nothing while neither is known.
 */
export function ItemCost(props: { item: BacklogItem }) {
  const spent = () => props.item.sheet.skills_used.reduce((sum, s) => sum + (s.tokens ?? 0), 0);
  const budget = () => props.item.sheet.budget_tokens;
  const usd = () => props.item.steps.reduce((sum, s) => sum + s.cost_micro_usd, 0) / 1e6;
  const tokens = () => {
    const b = budget();
    if (b == null) return spent() > 0 ? t("wk.cost", { n: kTokens(spent()) }) : null;
    return t("wk.cost_of", { n: kTokens(spent()), b: kTokens(b) });
  };
  const label = () => {
    const parts = [tokens(), usd() > 0 ? `$${usd().toFixed(2)}` : null].filter((p) => p != null);
    return parts.length ? parts.join(" · ") : null;
  };
  return (
    <Show when={label()}>
      {(l) => (
        <span
          class="wk-cost"
          classList={{ over: budget() != null && spent() > (budget() ?? 0) }}
          title={t("wk.cost_hint")}
        >
          {l()}
        </span>
      )}
    </Show>
  );
}

/**
 * Scope drift (spec 5 § 7): subtasks added to the sheet since it passed the gate. Nothing while
 * none was added.
 */
export function ItemDrift(props: { item: BacklogItem }) {
  const drift = () => {
    const framed = props.item.sheet.framed_subtasks;
    return framed == null ? 0 : Math.max(0, props.item.sheet.subtasks.length - framed);
  };
  return (
    <Show when={drift() > 0}>
      <span class="wk-cost over" title={t("wk.drift_hint")}>
        {t("wk.drift", { n: String(drift()) })}
      </span>
    </Show>
  );
}

/** Sheet diff (spec 5 § 7): the goal moved since the gate; the hint shows the agreed one. */
export function ItemGoalDrift(props: { item: BacklogItem }) {
  const framed = () => props.item.sheet.framed_goal;
  return (
    <Show when={framed() != null && framed() !== props.item.sheet.goal}>
      <span class="wk-cost over" title={t("wk.goal_drift_hint", { g: framed() ?? "" })}>
        {t("wk.goal_drift")}
      </span>
    </Show>
  );
}

/** The project, its colour then its name. */
export function ProjectTag(props: { id: string }) {
  const color = () => state.projects.find((p) => p.id === props.id)?.color ?? 0;
  return (
    <span class="wk-proj">
      <span class={`pdot p${color()}`} />
      <span class="wk-proj-n">{projectName(props.id)}</span>
    </span>
  );
}

/** When it last changed, short, the whole date on hover; nothing without a date. */
export function When(props: { at: number }) {
  return (
    <Show when={props.at > 0}>
      <time class="wk-when" dateTime={new Date(props.at * 1000).toISOString()} title={fullDate(props.at)}>
        {when(props.at)}
      </time>
    </Show>
  );
}

/**
 * The foot of a column: how many are shown of how many while more remain, and the mark that loads the next page
 * once it comes within 400 px of the bottom of its scroll.
 */
export function More(props: {
  pages: Pages;
  shown: number;
  total: number;
  load: () => void;
  quiet?: boolean;
}) {
  let el: HTMLDivElement | undefined;
  let io: IntersectionObserver | undefined;
  onMount(() => {
    if (!el) return;
    io = new IntersectionObserver((seen) => seen.some((s) => s.isIntersecting) && props.load(), {
      root: el.closest(".wk-scroll"),
      rootMargin: "0px 0px 400px 0px",
    });
    io.observe(el);
  });
  onCleanup(() => io?.disconnect());
  // A page that did not push the mark out of sight asks for the next one: observing again reports it.
  createEffect(
    on(
      () => props.pages.items.length,
      () => {
        if (!el || !io) return;
        io.unobserve(el);
        io.observe(el);
      },
      { defer: true },
    ),
  );
  return (
    <div class="wk-more muted" ref={el}>
      {props.pages.next && !props.quiet && props.total > props.shown
        ? t("wk.more_n", { n: props.total - props.shown })
        : ""}
    </div>
  );
}

/** The items in dense lines, in three sections: in progress, to do, done (folded). */
const STARTED = new Set(["doing", "test", "done"]);

/** What can be done on an item from its menu: open it, start it while it is not under way, copy its link, delete it. */
export const actionsOf = defineActions("ticket", (item: BacklogItem, open: () => void): Act[] => {
  const title = plainText(item.title);
  const after = (ok: boolean, message: string, undo?: () => void) => {
    if (!ok) return;
    bumpBacklog();
    toast(message, { undo });
  };
  const out: Act[] = [{ id: "open", label: t("wl.m.open"), run: open, keys: "Enter" }];
  if (!STARTED.has(item.status))
    out.push({
      id: "start",
      label: t("wl.m.start"),
      run: async () => after(await send({ cmd: "backlog_start", id: item.id }), t("wi.starting", { title })),
    });
  out.push({
    id: "copy",
    label: t("wl.m.copy"),
    run: () => {
      const url = new URL(location.href);
      url.searchParams.set("item", item.id);
      void navigator.clipboard?.writeText(url.toString()).then(() => toast(t("wl.m.copied")));
    },
  });
  out.push({
    id: "delete",
    label: t("ip.delete"),
    danger: true,
    keys: "Del",
    run: async () =>
      after(
        await send({ cmd: "backlog_remove", id: item.id }),
        t("tell.removed", { what: title }),
        () => void send({ cmd: "backlog_restore", project: item.project, id: item.id }).then(bumpBacklog),
      ),
  });
  return out;
});

export default function List(props: {
  sections: BacklogColumn[];
  label: Record<BacklogColumn, Key>;
  pages: (c: BacklogColumn) => Pages;
  shown: (c: BacklogColumn) => BacklogItem[];
  count: (c: BacklogColumn) => number;
  more: (c: BacklogColumn) => void;
  current: string | null;
  picked: Set<string>;
  opened: string | null;
  open: (i: BacklogItem) => void;
  /** The section a dragged line hovers, where it would land. */
  over: BacklogColumn | null;
  /** Starts dragging a line to another section. */
  onPointerDown: (e: PointerEvent) => void;
  showDone: boolean;
  toggleDone: () => void;
  showProject: boolean;
  filtered: boolean;
  /** Every section has its first page: before, lines of the shape of a row stand in, never empty sections. */
  ready: boolean;
  children?: JSX.Element;
}) {
  const menu = useActionMenu<BacklogItem>((item) => actionsOf(item, () => props.open(item)));
  return (
    <div class="wk-list wk-scroll" onPointerDown={(e) => props.onPointerDown(e)}>
      {props.children}
      <Show when={!props.ready}>
        <div aria-busy="true">
          <For each={[0, 1, 2, 3, 4, 5]}>
            {() => (
              <div class="ui-row" aria-hidden="true">
                <Skeleton width="16px" />
                <Skeleton width="60%" />
              </div>
            )}
          </For>
        </div>
      </Show>
      <For
        each={
          props.ready
            ? props.sections.filter((c) => c === "done" || props.filtered || props.count(c) > 0)
            : []
        }
      >
        {(c) => (
          <section
            aria-label={t(props.label[c])}
            data-col={c}
            classList={{ "wk-drop": true, target: props.over === c }}
          >
            <header class="wk-sec">
              <b>{t(props.label[c])}</b>
              <span class="muted">{props.count(c)}</span>
              <Show when={c === "done"}>
                <button
                  class="btn sm ghost"
                  type="button"
                  aria-expanded={props.showDone}
                  onClick={props.toggleDone}
                >
                  {props.showDone ? t("wl.hide") : t("wl.show")}
                </button>
              </Show>
            </header>
            <Show when={c !== "done" || props.showDone}>
              <For each={props.shown(c)}>
                {(item) => (
                  <div
                    data-id={item.id}
                    class="wk-line"
                    classList={{ picked: props.picked.has(item.id) }}
                    aria-current={props.current === item.id ? "true" : undefined}
                    {...menu.on(item)}
                  >
                    <Row
                      title={plainText(item.title)}
                      status={<StatusIcon item={item} />}
                      project={props.showProject ? <ProjectTag id={item.project} /> : undefined}
                      meta={<When at={item.updated_at} />}
                      onOpen={() => props.open(item)}
                      selected={props.current === item.id || props.opened === item.id}
                    >
                      <ItemBadge item={item} />
                      <Show when={mergeChecking(item)}>
                        <span class="sbadge test" title={t("wk.checking_title")}>
                          {t("wk.checking")}
                        </span>
                      </Show>
                    </Row>
                  </div>
                )}
              </For>
              <More
                pages={props.pages(c)}
                shown={props.shown(c).length}
                total={props.count(c)}
                load={() => props.more(c)}
                quiet={props.filtered}
              />
            </Show>
          </section>
        )}
      </For>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={actionsOf(m().of, () => props.open(m().of))} close={menu.close} />}
      </Show>
    </div>
  );
}

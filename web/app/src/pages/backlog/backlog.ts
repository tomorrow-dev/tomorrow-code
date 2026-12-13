import { createEffect, createSignal, on } from "solid-js";
import type { Backlog } from "../../gen/Backlog";
import type { BacklogColumn } from "../../gen/BacklogColumn";
import type { BacklogCounts } from "../../gen/BacklogCounts";
import type { BacklogItem } from "../../gen/BacklogItem";
import { http } from "../../net";

/** The tracked backlog of the projects in scope, or `"error"` when the daemon did not give it. */
export type Loaded = Backlog | "error" | null;

/** Bumped when the bar changes the backlog: the pages showing it read it again. */
const [backlogStamp, setStamp] = createSignal(0);

export { backlogStamp };
export const bumpBacklog = (): void => {
  setStamp((n) => n + 1);
};

export async function loadBacklog(scope: { p: string; v?: number }): Promise<Loaded> {
  try {
    const res = await http(`/api/backlog${scope.p ? `?p=${encodeURIComponent(scope.p)}` : ""}`, undefined, {
      background: true,
    });
    return res.ok ? ((await res.json()) as Backlog) : "error";
  } catch {
    return "error";
  }
}

/** The items of a page of a column. */
export const PAGE = 30;
/** The most a page can hold: what a refresh reloads at most. */
const MAX_PAGE = 200;

/** The six columns the daemon pages (`BacklogColumn`); the board shows them in the four `LANES`. */
export const BOARD: BacklogColumn[] = ["proposed", "framing", "todo", "doing", "test", "done"];
/** The five columns of the board (ADR 0022), left to right; each is named after the state a card dropped there takes. */
export const LANES: BacklogColumn[] = ["proposed", "framing", "todo", "doing", "done"];
/** The daemon's columns a lane of the board gathers: « En cours » holds only what started, in progress and to review. */
export const laneColumns = (lane: BacklogColumn): BacklogColumn[] =>
  lane === "doing" ? ["doing", "test"] : [lane];

/** What a column of the board has loaded. */
export interface Pages {
  items: BacklogItem[];
  /** The cursor of the next page; `null` once the column is whole. */
  next: string | null;
  ready: boolean;
  loading: boolean;
  error: boolean;
}

const blank = (): Pages => ({ items: [], next: null, ready: false, loading: false, error: false });

/**
 * The six columns of the daemon: the 30 newest items of each, the next pages when `more` asks, the counts of the
 * daemon. A change of project starts over; a change of the backlog (`backlogStamp`) reloads as much as was loaded.
 */
export function createBoard(project: () => string) {
  const [cols, setCols] = createSignal<Record<BacklogColumn, Pages>>(
    Object.fromEntries(BOARD.map((c) => [c, blank()])) as Record<BacklogColumn, Pages>,
  );
  const [counts, setCounts] = createSignal<BacklogCounts | null>(null);
  /** The rest of the answer: milestones, skills, views. */
  const [rest, setRest] = createSignal<Backlog | null>(null);
  let round = 0;
  const patch = (col: BacklogColumn, p: Partial<Pages>) =>
    setCols((c) => ({ ...c, [col]: { ...c[col], ...p } }));

  const pull = async (col: BacklogColumn, cursor: string | null, limit: number, keep: boolean) => {
    const mine = round;
    patch(col, { loading: true });
    const page = await loadColumn(project(), col, cursor, limit);
    if (mine !== round) return;
    if (page === "error" || page === null) return patch(col, { loading: false, error: true, ready: true });
    setCounts(page.counts);
    setRest(page);
    const have = keep ? cols()[col].items : [];
    const known = new Set(have.map((i) => `${i.project}/${i.id}`));
    patch(col, {
      items: steady(cols()[col].items, [
        ...have,
        ...page.items.filter((i) => !known.has(`${i.project}/${i.id}`)),
      ]),
      next: page.next_cursor,
      ready: true,
      loading: false,
      error: false,
    });
  };

  createEffect(
    on([project, backlogStamp], (now, prev) => {
      const fresh = !prev || prev[0] !== now[0];
      round += 1;
      for (const col of BOARD) {
        const had = cols()[col].items.length;
        if (fresh) setCols((c) => ({ ...c, [col]: blank() }));
        void pull(col, null, fresh ? PAGE : Math.min(MAX_PAGE, Math.max(PAGE, had)), false);
      }
    }),
  );

  return {
    cols,
    counts,
    rest,
    /** The next page of `col`, unless one is on its way or it is whole. */
    more: (col: BacklogColumn) => {
      const c = cols()[col];
      if (c.ready && !c.loading && c.next) void pull(col, c.next, PAGE, true);
    },
    /** Puts `item` at the head of `col` at once, with its counts; the next reload says what the daemon kept. */
    place: (item: BacklogItem, col: BacklogColumn) => {
      const same = (i: BacklogItem) => i.id === item.id && i.project === item.project;
      const from = BOARD.find((c) => cols()[c].items.some(same));
      setCols((c) => {
        const out = { ...c };
        for (const k of BOARD) out[k] = { ...c[k], items: c[k].items.filter((i) => !same(i)) };
        out[col] = { ...out[col], items: [item, ...out[col].items] };
        return out;
      });
      const n = counts();
      if (n && from && from !== col) setCounts({ ...n, [from]: n[from] - 1, [col]: n[col] + 1 });
    },
  };
}

export type Board = ReturnType<typeof createBoard>;

/** `next`, with each item that did not change kept as the object already shown: the list keeps its cards in place
 * instead of drawing them again on every reload. */
export function steady(before: BacklogItem[], next: BacklogItem[]): BacklogItem[] {
  if (before.length === 0) return next;
  const shown = new Map(before.map((i) => [`${i.project}/${i.id}`, i]));
  const same = (a: BacklogItem, b: BacklogItem) => JSON.stringify(a) === JSON.stringify(b);
  const out = next.map((i) => {
    const old = shown.get(`${i.project}/${i.id}`);
    return old && same(old, i) ? old : i;
  });
  return out.length === before.length && out.every((i, n) => i === before[n]) ? before : out;
}

/** One page of a column of the board, newest change first; `cursor` is the `next_cursor` of the page before. */
export async function loadColumn(
  project: string,
  status: BacklogColumn,
  cursor: string | null = null,
  limit = PAGE,
): Promise<Loaded> {
  const query = new URLSearchParams({ status, limit: String(limit) });
  if (project) query.set("p", project);
  if (cursor) query.set("cursor", cursor);
  try {
    const res = await http(`/api/backlog?${query}`, undefined, { background: true });
    return res.ok ? ((await res.json()) as Backlog) : "error";
  } catch {
    return "error";
  }
}

/**
 * The items of a column, newest change first, page after page while a whole page keeps to `more`; `null` when the
 * daemon did not give them.
 */
export async function readColumn(
  project: string,
  status: BacklogColumn,
  more: (i: BacklogItem) => boolean = () => true,
): Promise<Backlog | null> {
  const items: BacklogItem[] = [];
  let cursor: string | null = null;
  let page: Loaded;
  do {
    page = await loadColumn(project, status, cursor, MAX_PAGE);
    if (!page || page === "error") return null;
    items.push(...page.items);
    cursor = page.items.length > 0 && page.items.every(more) ? page.next_cursor : null;
  } while (cursor);
  return { ...page, items };
}

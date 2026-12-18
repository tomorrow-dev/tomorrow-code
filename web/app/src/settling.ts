import { createSignal } from "solid-js";

/** A decision settled on screen: its item leaves the « À toi » count with it, until the daemon and the backlog agree. */
export type Settling = { item: string; left: number | null };
type Book = ReadonlyMap<string, Settling>;

const [book, setBook] = createSignal<Book>(new Map());

/**
 * The entries still to hide: one stays while the daemon lists its decision, then until the items were read again
 * for a stamp after it left, so the count goes from the optimistic value straight to the daemon's.
 */
export function reconciled(map: Book, listed: ReadonlySet<string>, stamp: number, loaded: number): Book {
  const next = new Map<string, Settling>();
  for (const [id, s] of map) {
    if (listed.has(id)) {
      next.set(id, s);
      continue;
    }
    const left = s.left ?? stamp;
    if (loaded <= left) next.set(id, { item: s.item, left });
  }
  return next;
}

export function settleHere(ids: { id: string; item: string }[]): void {
  setBook(
    (m) => new Map([...m, ...ids.map((d): [string, Settling] => [d.id, { item: d.item, left: null }])]),
  );
}

export function unsettle(ids: string[]): void {
  setBook((m) => new Map([...m].filter(([id]) => !ids.includes(id))));
}

export const hiddenDecision = (id: string): boolean => book().has(id);
export const hiddenItem = (key: string): boolean => [...book().values()].some((s) => s.item === key);

export function reconcile(listed: ReadonlySet<string>, stamp: number, loaded: number): void {
  const next = reconciled(book(), listed, stamp, loaded);
  const same = next.size === book().size && [...next].every(([id, s]) => book().get(id)?.left === s.left);
  if (!same) setBook(next);
}

/** A silence this long, then pieces of text that come together: something holds the stream back. */
const STALL_MS = 1000;
/** Pieces this close to each other came together. */
const TOGETHER_MS = 20;
/** The pieces that make a burst. The daemon never sends two pieces of one block less than 50 ms apart. */
const BURST = 3;
/** The bursts after which the stream counts as buffered: one can be a tab that woke up. */
const BURSTS = 2;
const KEPT = 400;

export type StreamStats = {
  /** The pieces of text read, as ms from the first one. */
  arrivals: number[];
  bursts: number;
  /** ms between a piece's arrival and the next frame the page painted, the worst and the median. */
  paintMax: number;
  paintP50: number;
};

/**
 * Watches when the pieces of an answer reach the page. The daemon sends the text of an answer in
 * pieces at least 50 ms apart; a proxy that buffers delivers them late and all at once. Pass every
 * piece of text of the stream to `text`; `buffered` says when that happened twice.
 */
export function createStreamWatch(now: () => number = () => performance.now()) {
  let last = -1;
  let run = 0;
  let bursts = 0;
  let origin = -1;
  const arrivals: number[] = [];
  const paints: number[] = [];

  return {
    /** A new connection: what came before says nothing of the pieces of this one. */
    reset(): void {
      last = -1;
      run = 0;
    },
    /** A piece of text arrived. Returns true when it completed the second burst. */
    text(): boolean {
      const at = now();
      if (origin < 0) origin = at;
      arrivals.push(Math.round(at - origin));
      if (arrivals.length > KEPT) arrivals.shift();
      // A hidden tab gets its timers and frames throttled: nothing to learn from it.
      const visible = typeof document === "undefined" || !document.hidden;
      let completed = false;
      if (visible && last >= 0) {
        const gap = at - last;
        if (gap >= STALL_MS) run = 1;
        else if (run > 0 && gap <= TOGETHER_MS) {
          run++;
          if (run === BURST) {
            bursts++;
            completed = bursts === BURSTS;
          }
        } else run = 0;
      }
      last = at;
      if (typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => {
          paints.push(Math.round(now() - at));
          if (paints.length > KEPT) paints.shift();
        });
      }
      return completed;
    },
    stats(): StreamStats {
      const sorted = [...paints].sort((a, b) => a - b);
      return {
        arrivals: [...arrivals],
        bursts,
        paintMax: sorted.at(-1) ?? 0,
        paintP50: sorted[Math.floor(sorted.length / 2)] ?? 0,
      };
    },
  };
}

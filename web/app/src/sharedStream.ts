export interface StreamEvents {
  /** Where the stream opens, read each time it opens: it carries the `seq` the tab knows. */
  url(): string;
  /** The stream opened (true) or broke (false), here or in the tab that leads. */
  live(on: boolean): void;
  /** The daemon refused the stream for good (a restart, a 503): only in the tab that leads. */
  closed?(): void;
  /** The daemon no longer holds the `seq` asked: only in the tab that leads. */
  resync(): void;
  /** One message of the stream, read here or relayed by the tab that leads. */
  message(data: string): void;
}

type Relay = { data: string } | { live: boolean } | { ask: true };

const sharable = () =>
  typeof BroadcastChannel === "function" && typeof navigator !== "undefined" && navigator.locks !== undefined;

/**
 * An event stream shared by the tabs of this origin. The browser allows six connections per host: a stream held by
 * each tab made the other requests wait for tens of seconds. The tab that holds the lock `name` opens the stream and
 * relays each message on a `BroadcastChannel` of the same name; when it closes or hides, another tab takes the lock and
 * opens the stream again from the `seq` it knows. Without Web Locks (a page served over plain HTTP to another host)
 * or `BroadcastChannel`, each tab opens its own.
 */
export function createSharedStream(name: string, on: StreamEvents) {
  let source: EventSource | undefined;
  let channel: BroadcastChannel | undefined;
  let candidacy: AbortController | undefined;
  /** Set while this tab holds the lock: called, it gives the lock up. */
  let resign: (() => void) | undefined;
  let isLive = false;

  const live = (value: boolean) => {
    isLive = value;
    channel?.postMessage({ live: value } satisfies Relay);
    on.live(value);
  };

  const connect = () => {
    source?.close();
    const opened = new EventSource(on.url());
    source = opened;
    opened.onopen = () => live(true);
    opened.onerror = () => {
      live(false);
      if (opened.readyState === EventSource.CLOSED) on.closed?.();
    };
    opened.addEventListener("resync", () => on.resync());
    opened.onmessage = (e: MessageEvent<string>) => {
      channel?.postMessage({ data: e.data } satisfies Relay);
      on.message(e.data);
    };
  };

  const relayed = (m: Relay) => {
    if ("ask" in m) {
      if (source) channel?.postMessage({ live: isLive } satisfies Relay);
    } else if (resign) return;
    else if ("live" in m) on.live(m.live);
    else on.message(m.data);
  };

  return {
    /** Opens the stream, again from the current `seq` when this tab leads; else follows it and waits for the lock. */
    open(steal = false): void {
      if (resign || !sharable()) return connect();
      // Already following: the tab that leads says again whether its stream is open. Told to `steal`, this tab
      // takes the lock: the tab that leads may be frozen in the background with its stream silent.
      if (channel && !steal) return channel.postMessage({ ask: true } satisfies Relay);
      candidacy?.abort();
      if (!channel) {
        channel = new BroadcastChannel(name);
        channel.onmessage = (e: MessageEvent<Relay>) => relayed(e.data);
      }
      channel.postMessage({ ask: true } satisfies Relay);
      const mine = new AbortController();
      candidacy = mine;
      navigator.locks
        .request(name, steal ? { steal: true } : { signal: mine.signal }, () =>
          mine.signal.aborted
            ? undefined
            : new Promise<void>((done) => {
                resign = done;
                connect();
              }),
        )
        .catch(() => undefined);
    },
    /** Closes the stream and gives the lock to another tab, or stops waiting for it. */
    close(): void {
      source?.close();
      source = undefined;
      candidacy?.abort();
      candidacy = undefined;
      resign?.();
      resign = undefined;
      channel?.close();
      channel = undefined;
    },
    /** Open, or waiting for the lock with the messages relayed. */
    active: () => source !== undefined || channel !== undefined,
  };
}

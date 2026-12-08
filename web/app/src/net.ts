import { type Accessor, createSignal } from "solid-js";
import { t } from "./i18n";
import { toast } from "./ui";

export interface HttpOptions {
  /** Statuses the caller expects and shows itself: not reported. */
  expect?: number[];
  /** A poll or a read in the background: the connection banner speaks for it, no toast. */
  background?: boolean;
  /** Offered as "Retry" in the error toast when the failure may pass: no network, or a 5xx. */
  retry?: () => void;
}

/** An error the person must see: in a toast, with "Retry" when it makes sense. */
export function report(message: string, retry?: () => void): void {
  toast(message, { error: true, ms: 8000, retry });
}

/**
 * The only way the app talks to the daemon: `fetch`, with every failure made visible. A cut network,
 * a 4xx/5xx (with the text of the server) and a body that is not JSON each show an error toast,
 * unless the caller expects them. It resolves and rejects like `fetch`.
 */
export async function http(input: string, init?: RequestInit, opts: HttpOptions = {}): Promise<Response> {
  const quiet = opts.background === true;
  let res: Response;
  try {
    res = await fetch(input, init);
  } catch (error) {
    if (!quiet) report(t("toast.unreachable"), opts.retry);
    throw error;
  }
  if (!res.ok && !quiet && !opts.expect?.includes(res.status)) {
    const reason = (
      await res
        .clone()
        .text()
        .catch(() => "")
    ).trim();
    report(
      reason || t("toast.failed", { status: String(res.status) }),
      res.status >= 500 ? opts.retry : undefined,
    );
  }
  const json = res.json.bind(res);
  res.json = async () => {
    try {
      return await json();
    } catch (error) {
      if (!quiet) report(t("toast.bad_reply", { url: input.split("?")[0] ?? input }), opts.retry);
      throw error;
    }
  };
  return res;
}

/** A page read: the JSON of `url`, or an error when the daemon refuses or is unreachable (the resource then has `.error`). */
export async function getJson<T>(url: string): Promise<T> {
  const res = await http(url, undefined, { background: true });
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  return (await res.json()) as T;
}

/**
 * A long action that must not be sent twice: `busy()` while it runs, for the `disabled` and
 * `aria-busy` of its button; a second call meanwhile does nothing.
 */
export function inFlight<A extends unknown[]>(
  action: (...args: A) => Promise<unknown>,
): [Accessor<boolean>, (...args: A) => Promise<void>] {
  const [busy, setBusy] = createSignal(false);
  const run = async (...args: A) => {
    if (busy()) return;
    setBusy(true);
    try {
      await action(...args);
    } finally {
      setBusy(false);
    }
  };
  return [busy, run];
}

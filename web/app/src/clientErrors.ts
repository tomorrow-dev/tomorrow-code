import type { ClientErrorReport } from "./gen/ClientErrorReport";
import { http } from "./net";

const SAME_MS = 10_000;
const MAX = 20;
const STACK_LINES = 6;

/** What the daemon is told of an error: its message, a short stack, the page; nothing the person typed. */
export function reportOf(error: unknown, page: string): ClientErrorReport {
  const e = error instanceof Error ? error : null;
  const message = e ? e.message : typeof error === "string" ? error : "Unknown error";
  return {
    message: message.slice(0, 500),
    stack: (e?.stack ?? "").split("\n").slice(0, STACK_LINES).join("\n").slice(0, 2000),
    page,
  };
}

/** The anti-bounce: the same message is sent once per `SAME_MS`, and at most `MAX` per load. */
export function debouncer(now: () => number = Date.now): (message: string) => boolean {
  const last = new Map<string, number>();
  let sent = 0;
  return (message) => {
    const at = now();
    const before = last.get(message);
    if (sent >= MAX || (before !== undefined && at - before < SAME_MS)) return false;
    last.set(message, at);
    sent++;
    return true;
  };
}

/**
 * Sends the uncaught errors and unhandled rejections of the page to the daemon, which keeps them for the
 * System page. Silent when the daemon does not answer: an error of the report must not make another.
 */
export function installClientErrors(): void {
  const allow = debouncer();
  const send = (error: unknown) => {
    const report = reportOf(error, location.pathname);
    if (!allow(report.message)) return;
    void http(
      "/api/client-errors",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(report),
      },
      { background: true },
    ).catch(() => {});
  };
  window.addEventListener("error", (e) => send(e.error ?? e.message));
  window.addEventListener("unhandledrejection", (e) => send(e.reason));
}

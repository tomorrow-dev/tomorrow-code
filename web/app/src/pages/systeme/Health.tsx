import { createMemo, createSignal, For, type JSX, Show } from "solid-js";
import { send, state } from "../../data";
import { ago } from "../../format";
import type { SystemReport } from "../../gen/SystemReport";
import { t } from "../../i18n";
import { toast } from "../../ui";

interface Problem {
  id: string;
  said: string;
  why: string;
  button: string;
  fix: () => void;
}

const hostName = (id: string) => state.hosts.find((h) => h.id === id)?.name ?? id;

/** What does not go well, one sentence each, with the one button that mends it. */
export function problemsOf(r: SystemReport, recheck: () => void): Problem[] {
  const out: Problem[] = [];
  for (const h of r.hosts) {
    const name = hostName(h.host);
    if (h.last_seen !== null)
      out.push({
        id: `off:${h.host}`,
        said: t("sys.p.offline", { name }),
        why: t("sys.p.offline_why", { since: ago(h.last_seen) }),
        button: t("sys.p.reconnect"),
        fix: recheck,
      });
    else if ((h.disk_pct ?? 0) >= 90)
      out.push({
        id: `disk:${h.host}`,
        said: t("sys.p.disk", { n: h.disk_pct ?? 0 }),
        why: h.clean_note ?? t("sys.p.disk_why"),
        button: t("sys.p.free"),
        fix: () => {
          void send({ cmd: "clean_worktrees", host: h.host });
          toast(t("sys.cleaned", { name }));
          recheck();
        },
      });
  }
  if (r.service_offer)
    out.push({
      id: "service",
      said: t("sys.p.service"),
      why: t("sys.p.service_why"),
      button: t("sys.p.install"),
      fix: () => {
        void send({ cmd: "answer_service_offer", install: true });
        recheck();
      },
    });
  return out;
}

/**
 * The state of the system in one sentence: « Everything is running well », or a card per problem with the button
 * that fixes it. The detail of every check stays one tap away.
 */
export function Health(props: {
  report: SystemReport | undefined;
  failed: boolean;
  checking: boolean;
  recheck: () => void;
  children: JSX.Element;
}) {
  const [busy, setBusy] = createSignal<string | null>(null);
  const problems = createMemo(() => (props.report ? problemsOf(props.report, props.recheck) : []));
  const mend = (p: Problem) => {
    setBusy(p.id);
    p.fix();
    setTimeout(() => setBusy(null), 1500);
  };
  return (
    <>
      <Show when={props.failed}>
        <section class="card health bad" role="alert">
          <h2>{t("sys.cant")}</h2>
          <p class="muted">{t("sys.cant_why")}</p>
          <button class="btn primary" type="button" onClick={props.recheck}>
            {t("sys.p.restart")}
          </button>
        </section>
      </Show>
      <Show when={!props.failed && props.checking && !props.report}>
        <section class="card health" aria-busy="true" role="status">
          <h2>{t("sys.checking")}</h2>
          <p class="muted">{t("sys.checking_h")}</p>
        </section>
      </Show>
      <Show when={!props.failed && props.report}>
        <Show
          when={problems().length > 0}
          fallback={
            <section class="card health ok" role="status">
              <h2>
                <span aria-hidden="true">✓ </span>
                {t("sys.ok")}
              </h2>
              <p class="muted">{t("sys.ok_h")}</p>
            </section>
          }
        >
          <Show when={problems().length > 1}>
            <h2 class="health-n">{t("sys.n_problems", { n: problems().length })}</h2>
          </Show>
          <For each={problems()}>
            {(p) => (
              <section class="card health warn" role="alert">
                <h2>{p.said}</h2>
                <p class="muted">{p.why}</p>
                <button class="btn primary" type="button" disabled={busy() === p.id} onClick={() => mend(p)}>
                  {busy() === p.id ? t("sys.checking_short") : p.button}
                </button>
              </section>
            )}
          </For>
        </Show>
        <details class="sys-detail">
          <summary>{t("sys.detail")}</summary>
          {props.children}
        </details>
      </Show>
    </>
  );
}

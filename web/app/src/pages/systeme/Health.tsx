import { createMemo, createSignal, For, Show } from "solid-js";
import { send, state } from "../../data";
import { ago } from "../../format";
import type { SystemReport } from "../../gen/SystemReport";
import { t } from "../../i18n";
import { navigate } from "../../router";
import { toast } from "../../ui";
import { SetRow } from "../reglages/Fields";

interface Problem {
  id: string;
  said: string;
  why: string;
  button: string;
  fix: () => void;
}

const hostName = (id: string) => state.hosts.find((h) => h.id === id)?.name ?? id;
/** From these, a computer is too busy for « everything is fine ». */
const CPU_HOT = 85;
const RAM_HOT = 90;
const DISK_FULL = 90;

/** What does not go well, one sentence each, with the one button that mends it. */
export function problemsOf(r: SystemReport, recheck: () => void): Problem[] {
  const out: Problem[] = [];
  const running = () => navigate("/sessions?filter=running");
  for (const h of r.hosts) {
    const name = hostName(h.host);
    if (h.last_seen !== null) {
      out.push({
        id: `off:${h.host}`,
        said: t("sys.p.offline", { name }),
        why: t("sys.p.offline_why", { since: ago(h.last_seen) }),
        button: t("sys.p.reconnect"),
        fix: recheck,
      });
      continue;
    }
    if ((h.disk_pct ?? 0) >= DISK_FULL)
      out.push({
        id: `disk:${h.host}`,
        said: t("sys.p.disk", { name, n: h.disk_pct ?? 0 }),
        why: h.clean_note ?? t("sys.p.disk_why"),
        button: t("sys.p.free"),
        fix: () => {
          void send({ cmd: "clean_worktrees", host: h.host });
          toast(t("sys.cleaned", { name }));
          recheck();
        },
      });
    if ((h.cpu_pct ?? 0) >= CPU_HOT)
      out.push({
        id: `cpu:${h.host}`,
        said: t("sys.p.cpu", { name, n: h.cpu_pct ?? 0 }),
        why: h.note ?? t("sys.p.busy_why"),
        button: t("sys.p.running"),
        fix: running,
      });
    else if ((h.ram_pct ?? 0) >= RAM_HOT)
      out.push({
        id: `ram:${h.host}`,
        said: t("sys.p.ram", { name, n: h.ram_pct ?? 0 }),
        why: h.note ?? t("sys.p.busy_why"),
        button: t("sys.p.running"),
        fix: running,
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
 * The state of the system in one row: « Everything is fine » only when it is true (every computer answers, none is
 * full or out of breath), else a row per problem with the button that mends it.
 */
export function Health(props: {
  report: SystemReport | undefined;
  failed: boolean;
  checking: boolean;
  recheck: () => void;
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
        <SetRow title={t("sys.cant")} hint={t("sys.cant_why")}>
          <button class="btn sm" type="button" onClick={props.recheck}>
            {t("sys.p.restart")}
          </button>
        </SetRow>
      </Show>
      <Show when={!props.failed && props.checking && !props.report}>
        <SetRow title={t("sys.checking")} hint={t("sys.checking_h")} />
      </Show>
      <Show when={!props.failed && props.report}>
        <Show
          when={problems().length > 0}
          fallback={
            <div class="sys-ok" role="status">
              <SetRow title={t("sys.ok")} hint={t("sys.ok_h")} />
            </div>
          }
        >
          <For each={problems()}>
            {(p) => (
              <div class="sys-warn" role="alert">
                <SetRow title={p.said} hint={p.why}>
                  <button class="btn sm" type="button" disabled={busy() === p.id} onClick={() => mend(p)}>
                    {busy() === p.id ? t("sys.checking_short") : p.button}
                  </button>
                </SetRow>
              </div>
            )}
          </For>
        </Show>
      </Show>
    </>
  );
}

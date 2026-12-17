import { createEffect, createSignal, For, type JSX, on, onCleanup, Show } from "solid-js";
import { act } from "../../activity/store";
import { ask, refusalQuiet, sandboxSeen, send, simulated, state } from "../../data";
import { ago, clock, nowSecs, projectName, shortDate } from "../../format";
import type { Access } from "../../gen/Access";
import type { AuditEvent } from "../../gen/AuditEvent";
import type { ClientError } from "../../gen/ClientError";
import type { Command } from "../../gen/Command";
import type { Device } from "../../gen/Device";
import type { HostReport } from "../../gen/HostReport";
import type { Pairing } from "../../gen/Pairing";
import type { Reply } from "../../gen/Reply";
import type { SandboxMode } from "../../gen/SandboxMode";
import type { SandboxReport } from "../../gen/SandboxReport";
import type { SystemReport } from "../../gen/SystemReport";
import type { Key } from "../../i18n";
import { say, t } from "../../i18n";
import { disablePush, enablePush, pushSupported, testPush } from "../../push";
import { createResource } from "../../resource";
import { href } from "../../router";
import { ask as question, toast } from "../../ui";
import { ErrorCard } from "../../ui/ErrorCard";
import { Select } from "../../ui/Select";
import { Rich } from "../session/Rich";
import { More, SetRow, StatusLine } from "../settings/Fields";
import { EmptyBig } from "../shared/EmptyBig";
import { Health } from "./Health";
import "./system.css";
import { getJson, http } from "../../net";
import { NewsHistory } from "../shared/WhatsNew";

const load = (): Promise<SystemReport> => getJson("/api/system");
const loadProblems = (): Promise<ClientError[]> => getJson("/api/client-errors");

/** The issue form of the project, filled with what the daemon kept of the error: no personal data. */
export function issueUrl(e: ClientError): string {
  const body = `Message: ${e.message}\nPage: ${e.page}\nVersion: ${e.version}`;
  const query = new URLSearchParams({ title: `Web client error: ${e.message.slice(0, 80)}`, body });
  return `https://github.com/tomorrow-dev/tomorrow-code/issues/new?${query}`;
}

const pct = (n: number | null) => t("sys.pct", { n: n ?? 0 });
const kv = (k: string, v: string) => t("sys.kv", { k, v });

/** The names a device takes when nobody named it: `Browser`, `Browser 2`… */
const GENERIC: Record<string, string> = {
  Browser: "browser",
  Navigateur: "browser",
  Phone: "phone",
  Téléphone: "phone",
  Desktop: "desktop",
  Appareil: "device",
};

/** A device as a person says it: « Brave on Linux » from the `Brave · Linux` given at pairing, « Browser » for the
 * names of before, its own name otherwise. */
export function deviceName(d: Device): string {
  const named = /^(.+) · (.+?)(?: \d+)?$/.exec(d.name);
  if (named) return t("sys.dev_on", { app: named[1] ?? "", os: named[2] ?? "" });
  const plain = /^(.+?)(?: \d+)?$/.exec(d.name)?.[1] ?? d.name;
  const kind = GENERIC[plain];
  return kind ? t(`sys.dev.${kind}` as Key) : d.name;
}

/** « Added on 11 Dec. » from the `Added 2026-12-11` of the daemon. */
function deviceAdded(d: Device): string {
  const day = /^Added (\d{4}-\d{2}-\d{2})$/.exec(d.detail)?.[1];
  return day ? t("sys.dev_added", { when: shortDate(Date.parse(day) / 1000) }) : d.detail;
}

/** A refusal by a rule in words, the rule itself as meta: `Bash(sudo rm:*)` reads « the command “sudo rm” ». */
function auditWords(a: AuditEvent): { text: string; rule: string | null } {
  const m = /^`([^`]+)` refused by rule (.+?)(?: \((.+)\))?$/.exec(a.text);
  if (!m) return { text: a.text, rule: null };
  const rule = m[2] ?? "";
  const cmd = /^Bash\((.+?)(?::\*| \*)?\)$/.exec(rule)?.[1];
  const file = /^(?:Edit|Write|Read)\((.+)\)$/.exec(rule)?.[1];
  const what = cmd
    ? t("sys.rule_cmd", { cmd })
    : file
      ? t("sys.rule_file", { path: file })
      : t("sys.rule_tool", { tool: m[1] ?? "" });
  return { text: t("sys.rule_blocked", { what }), rule };
}

/** `tmrw remote add` through the daemon: the computer set up over SSH, the accounts picked sent along. */
function AddOverSsh(p: { done: () => void }) {
  const [host, setHost] = createSignal("");
  const [chosen, setChosen] = createSignal<string[]>([]);
  const [dev, setDev] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [why, setWhy] = createSignal("");
  const submit = async () => {
    const name = host().trim();
    if (!name || busy()) return;
    setBusy(true);
    setWhy("");
    toast(t("sys.ssh_adding", { host: name }));
    // The daemon rejects a failed bootstrap with its cause as the body: shown as is.
    const cause = await http(
      "/api/commands",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          cmd: "add_host",
          host: name,
          accounts: chosen(),
          dev: dev(),
        } satisfies Command),
      },
      { expect: [422] },
    )
      .then(async (res) => {
        if (!res.ok) return (await res.text()) || String(res.status);
        const reply = (await res.json()) as Reply;
        if (reply.reply === "answer") toast(reply.text);
        return "";
      })
      .catch((e: unknown) => String(e));
    setBusy(false);
    if (cause) {
      setWhy(cause);
      toast(t("sys.ssh_failed", { host: name }), { error: true });
    } else p.done();
  };
  return (
    <div class="ssh-add">
      <b class="strong">{t("sys.ssh_title")}</b>
      <input
        class="input"
        name="ssh-host"
        placeholder={t("sys.ssh_host")}
        aria-label={t("sys.ssh_host")}
        value={host()}
        onInput={(e) => setHost(e.currentTarget.value)}
        onKeyDown={(e) => e.key === "Enter" && void submit()}
      />
      <div class="chips" role="group" aria-label={t("sys.ssh_accounts")}>
        <For each={state.accounts}>
          {(a) => (
            <button
              class="chip"
              type="button"
              aria-pressed={chosen().includes(a.id)}
              onClick={() =>
                setChosen(
                  chosen().includes(a.id) ? chosen().filter((id) => id !== a.id) : [...chosen(), a.id],
                )
              }
            >
              {a.provider}/{a.name}
            </button>
          )}
        </For>
        <button class="chip" type="button" aria-pressed={dev()} onClick={() => setDev(!dev())}>
          {t("sys.ssh_dev")}
        </button>
      </div>
      <button class="btn sm" type="button" disabled={busy() || !host().trim()} onClick={() => void submit()}>
        {t("sys.ssh_add")}
      </button>
      <Show when={why()}>
        <pre class="code bad">{why()}</pre>
      </Show>
    </div>
  );
}

function Host(props: { h: HostReport; refetch: () => void }) {
  const h = () => props.h;
  const name = () => state.hosts.find((x) => x.id === h().host)?.name ?? h().host;
  const projects = () =>
    state.projects
      .filter((p) => p.host === h().host)
      .map((p) => projectName(p.id))
      .join(", ");
  const online = () => h().last_seen === null;
  const hint = () =>
    online()
      ? [
          kv(t("sys.cpu"), pct(h().cpu_pct)),
          kv(t("sys.ram"), pct(h().ram_pct)),
          kv(t("sys.disk"), pct(h().disk_pct)),
          projects(),
        ]
          .filter(Boolean)
          .join(" · ")
      : t("sys.unreachable", { since: ago(h().last_seen ?? 0) });
  const forget = () =>
    void question(t("sys.forget_q", { name: name() }), {
      choices: [t("sys.forget_named", { name: name() })],
    }).then((yes) => {
      if (!yes) return;
      void send({ cmd: "forget_host", host: h().host }).then(props.refetch);
    });
  return (
    <SetRow title={name()} hint={hint()} words={projects()}>
      <Show
        when={online()}
        fallback={
          <button class="btn sm ghost" type="button" onClick={forget}>
            {t("sys.forget")}
          </button>
        }
      >
        <Show when={h().update_to}>
          <span class="tag warn">{t("sys.update_avail", { v: h().update_to ?? "" })}</span>
        </Show>
        <span class="meta">{t("sys.version", { v: h().version })}</span>
      </Show>
    </SetRow>
  );
}

function Devices(props: { list: Device[]; refetch: () => void }) {
  const sorted = () =>
    [...props.list].sort((a, b) => Number(b.current) - Number(a.current) || Number(b.seen) - Number(a.seen));
  const revoke = (d: Device) => {
    const name = deviceName(d);
    void question(t("sys.revoke_q", { name }), { choices: [t("sys.revoke_named", { name })] }).then((yes) => {
      if (!yes) return;
      void send({ cmd: "revoke_device", name: d.name }).then((ok) => {
        if (ok) toast(t("sys.revoked", { name }));
        props.refetch();
      });
    });
  };
  return (
    <For each={sorted()}>
      {(d) => (
        <SetRow class="sys-dev" title={deviceName(d)} words={d.name}>
          <Show when={d.current}>
            <span class="tag">{t("sys.this_device")}</span>
          </Show>
          <Show when={d.push}>
            <span class="tag">{t("sys.push")}</span>
          </Show>
          <span class="meta">
            {d.current ? deviceAdded(d) : `${deviceAdded(d)} · ${t("sys.seen", { when: ago(d.seen) })}`}
          </span>
          <Show when={!d.current}>
            <button class="btn sm ghost sys-dev-x" type="button" onClick={() => revoke(d)}>
              {t("sys.revoke")}
            </button>
          </Show>
        </SetRow>
      )}
    </For>
  );
}

const MODES: SandboxMode[] = ["auto_allow", "regular", "off"];

function Sandbox(props: { s: SandboxReport; refetch: () => void }) {
  const s = () => props.s;
  const [pattern, setPattern] = createSignal("");
  /** Saved through the common action line: the reason of a refusal on the row, « Undo » when there is an inverse. */
  const save = (target: string, cmd: Command, inverse?: Command) =>
    void act({
      label: t("sys.sb.saved"),
      target,
      key: "sandbox",
      run: async () => {
        const why = await refusalQuiet(cmd);
        props.refetch();
        return why;
      },
      undo: inverse
        ? async () => {
            await refusalQuiet(inverse);
            props.refetch();
          }
        : undefined,
    });
  const ns = () => t(`sys.sb.${s().namespaces}` as Key);
  return (
    <>
      <SetRow
        title={t("sys.sb.mode")}
        hint={t("sys.sb.mode_h")}
        words={t("sys.sandbox")}
        status={<StatusLine key="sandbox:mode" />}
      >
        <Select
          label={t("sys.sb.mode")}
          value={s().mode}
          choices={MODES.map((m) => ({ value: m, label: t(`sys.sb.${m}` as Key) }))}
          start
          onPick={(m) =>
            save(
              "sandbox:mode",
              { cmd: "set_sandbox_mode", mode: m as SandboxMode },
              { cmd: "set_sandbox_mode", mode: s().mode },
            )
          }
        />
      </SetRow>
      <SetRow
        title={t("sys.sb.strict")}
        hint={t("sys.sb.strict_h")}
        words={t("sys.sandbox")}
        status={<StatusLine key="sandbox:strict" />}
      >
        <button
          class="av-sw"
          type="button"
          role="switch"
          aria-checked={s().strict}
          aria-label={t("sys.sb.strict")}
          onClick={() =>
            save(
              "sandbox:strict",
              { cmd: "set_sandbox_strict", strict: !s().strict },
              { cmd: "set_sandbox_strict", strict: s().strict },
            )
          }
        />
      </SetRow>
      <SetRow
        title={t("sys.sb.excluded")}
        hint={s().excluded.length ? s().excluded.join(", ") : t("sys.sb.none")}
        words={t("sys.sandbox")}
        status={<StatusLine key="sandbox:excluded" />}
      >
        <form
          class="sys-form"
          onSubmit={(e) => {
            e.preventDefault();
            const p = pattern().trim();
            if (!p) return;
            save("sandbox:excluded", { cmd: "exclude_sandbox_command", pattern: p });
            setPattern("");
          }}
        >
          <input
            class="input"
            name="sandbox-exclude"
            value={pattern()}
            placeholder={t("sys.sb.exclude_ph")}
            aria-label={t("sys.sb.excluded")}
            onInput={(e) => setPattern(e.currentTarget.value)}
          />
          <button class="btn sm" type="submit">
            {t("sys.sb.exclude_btn")}
          </button>
        </form>
      </SetRow>
      <SetRow
        title={t("sys.sb.deps")}
        hint={[
          kv(t("sys.sb.bwrap"), s().bwrap ?? t("sys.sb.missing")),
          kv(t("sys.sb.seccomp"), t(s().unix_sockets ? "sys.sb.sockets_on" : "sys.sb.sockets_off")),
          kv(t("sys.sb.ns"), s().reason ? `${ns()} · ${s().reason}` : ns()),
        ].join(" · ")}
        words={t("sys.sandbox")}
      />
    </>
  );
}

/** Notifications on this device: turn them on, send a test, turn them off. */
export function PushRow() {
  const [report, { refetch }] = createResource(load);
  const on = () => report()?.devices.some((d) => d.current && d.push) ?? false;
  return (
    <Show when={pushSupported()}>
      <SetRow title={t("sys.push_here")} hint={on() ? t("sys.push_here_on") : t("sys.push_here_off")}>
        <Show
          when={on()}
          fallback={
            <button
              class="btn sm"
              type="button"
              onClick={() =>
                void enablePush().then((ok) => {
                  if (ok) void testPush();
                  else toast(t("sys.push_none"), { error: true });
                  void refetch();
                })
              }
            >
              {t("sys.push_on")}
            </button>
          }
        >
          <button
            class="btn sm ghost"
            type="button"
            onClick={() => void testPush().then((ok) => toast(t(ok ? "sys.push_sent" : "sys.push_failed")))}
          >
            {t("sys.push_test")}
          </button>
          <button
            class="btn sm ghost"
            type="button"
            onClick={() => void disablePush().then(() => void refetch())}
          >
            {t("sys.push_off")}
          </button>
        </Show>
      </SetRow>
    </Show>
  );
}

/** The computers, the devices, the sandbox, the maintenance and the security log, as a section of Settings. */
export function SystemSection(props: { children?: JSX.Element }) {
  const [report, { refetch }] = createResource(load);
  const [problems, { refetch: refetchProblems }] = createResource(loadProblems);
  // A session told another sandbox mode (`/sandbox` in a terminal): the switches follow it.
  createEffect(on(sandboxSeen, () => void refetch(), { defer: true }));
  const [adding, setAdding] = createSignal(false);
  const [skip, setSkip] = createSignal(false);
  const alone = () => simulated() === "empty" || (!!report() && report()!.devices.length <= 1);
  const empty = () => alone() && !skip() && !report.loading;
  const [pair, setPair] = createSignal<Pairing | null>(null);
  const [access, { refetch: refetchAccess }] = createResource(() => getJson<Access>("/api/access"));
  const [ttl, setTtl] = createSignal(299);
  let timer: ReturnType<typeof setInterval> | undefined;
  onCleanup(() => clearInterval(timer));

  const openPair = async () => {
    const res = await http("/api/pairing");
    if (!res.ok) return;
    const p = (await res.json()) as Pairing;
    setPair(p);
    clearInterval(timer);
    timer = setInterval(() => {
      const left = p.expires_at - nowSecs();
      setTtl(left);
      if (left <= 0) {
        clearInterval(timer);
        setPair(null);
      }
    }, 1000);
    setTtl(p.expires_at - nowSecs());
  };
  const join = (code: string) => {
    setAdding(false);
    void ask({ cmd: "join_host", code }).then((reply) => {
      if (reply?.reply === "answer") {
        toast(t("sys.joined", { host: reply.text }));
        void refetch();
      } else if (reply) toast(t("sys.join_failed"), { error: true });
    });
  };

  return (
    <div class="pg-systeme">
      <Show
        when={!empty()}
        fallback={
          <EmptyBig
            title={t("empty.system")}
            text={t("empty.system_d")}
            actions={[
              {
                label: t("empty.system_act"),
                run: () => {
                  setSkip(true);
                  void openPair();
                },
              },
            ]}
          />
        }
      >
        <Health
          report={report()}
          failed={!!report.error}
          checking={report.loading}
          recheck={() => void refetch()}
        />
        <Show when={report()}>
          {(r) => (
            <>
              <h3 class="sys-h">
                {t("sys.hosts")}
                <button class="btn sm ghost" type="button" onClick={() => setAdding(!adding())}>
                  {t("sys.add_host")}
                </button>
              </h3>
              <For each={r().hosts}>{(h) => <Host h={h} refetch={() => void refetch()} />}</For>
              <Show when={adding()}>
                <SetRow title={t("sys.add_machine")} wide>
                  <ol class="sys-steps">
                    <li>
                      {t("sys.add_1")} <code>curl -fsSL tmrw.sh | sh</code> {t("sys.add_then")}{" "}
                      <code>tmrw daemon --join</code>
                    </li>
                    <li>
                      {t("sys.add_2")}{" "}
                      <input
                        class="input sys-code"
                        name="join-code"
                        inputmode="numeric"
                        maxlength="6"
                        placeholder="000000"
                        aria-label={t("sys.add_2")}
                        ref={(el) => queueMicrotask(() => el.focus())}
                        onInput={(e) => {
                          if (e.currentTarget.value.length !== 6) return;
                          const code = e.currentTarget.value;
                          e.currentTarget.value = "";
                          join(code);
                        }}
                      />
                    </li>
                    <li>{t("sys.add_3")}</li>
                  </ol>
                  <AddOverSsh
                    done={() => {
                      setAdding(false);
                      void refetch();
                    }}
                  />
                </SetRow>
              </Show>

              <h3 class="sys-h">
                {t("sys.devices")}
                <button class="btn sm ghost" type="button" onClick={() => void openPair()}>
                  {t("sys.pair")}
                </button>
              </h3>
              <Devices list={r().devices} refetch={() => void refetch()} />
              <Show when={pair()}>
                {(p) => (
                  <SetRow title={t("sys.scan")} wide>
                    <div class="pair">
                      <div class="qr" aria-label={t("sys.qr")} innerHTML={p().qr_svg} />
                      <div>
                        <p class="muted">
                          {t("sys.pair_text")}{" "}
                          <b class="num strong">
                            {Math.floor(ttl() / 60)}:{String(Math.max(0, ttl() % 60)).padStart(2, "0")}
                          </b>
                          . {t("sys.pair_net")}
                        </p>
                        <ol>
                          <li>{t("sys.pair_1")}</li>
                          <li>{t("sys.pair_2")}</li>
                          <li>{t("sys.pair_3")}</li>
                        </ol>
                        <p class="muted">
                          {t("sys.pair_cli")} <code>tmrw web pair</code> {t("sys.pair_cli2")}
                        </p>
                      </div>
                    </div>
                  </SetRow>
                )}
              </Show>

              <More>
                <Show when={access.error}>
                  <ErrorCard what={t("sys.what_access")} retry={() => void refetchAccess()} />
                </Show>
                <Show when={access()}>
                  {(a) => (
                    <SetRow
                      title={t("sys.access")}
                      hint={
                        a().funnel
                          ? t("sys.funnel")
                          : a().state === "served"
                            ? t("sys.served")
                            : a().state === "absent"
                              ? t("sys.absent")
                              : a().activation_url
                                ? t("sys.activation")
                                : t("sys.not_served")
                      }
                      wide
                    >
                      <div class="pair">
                        <Show when={a().qr_svg}>
                          <div class="qr" aria-label={t("sys.qr")} innerHTML={a().qr_svg ?? ""} />
                        </Show>
                        <div>
                          <Show when={a().state === "served"}>
                            <code>{a().url}</code>
                          </Show>
                          <Show when={a().activation_url}>
                            {(link) => (
                              <a href={link()} target="_blank" rel="noreferrer">
                                {link()}
                              </a>
                            )}
                          </Show>
                          <Show when={a().state === "not_served" && !a().activation_url}>
                            <code>{a().serve_command}</code>
                          </Show>
                          <Show when={a().state === "absent"}>
                            <code>{a().ssh_command}</code>{" "}
                            <a href={a().install_url} target="_blank" rel="noreferrer">
                              {t("sys.install")}
                            </a>
                          </Show>
                        </div>
                      </div>
                    </SetRow>
                  )}
                </Show>
                <Show when={r().sandbox}>{(sb) => <Sandbox s={sb()} refetch={() => void refetch()} />}</Show>
                <For each={r().maintenance}>
                  {(m) => (
                    <SetRow title={t(`sys.m.${m.id}_title` as Key)} hint={say(m.detail)}>
                      <Show
                        when={m.id === "retention"}
                        fallback={
                          <button
                            class="btn sm"
                            type="button"
                            onClick={() => {
                              void send({ cmd: "run_maintenance", id: m.id });
                              toast(t(`sys.m.${m.id}` as Key));
                            }}
                          >
                            {t(`sys.m.${m.id}_btn` as Key)}
                          </button>
                        }
                      >
                        <a class="btn sm" href={href("/settings/general")}>
                          {t("sys.m.retention_btn")}
                        </a>
                      </Show>
                    </SetRow>
                  )}
                </For>
                <Show when={problems.error}>
                  <ErrorCard what={t("sys.what_problems")} retry={() => void refetchProblems()} />
                </Show>
                <For each={problems()}>
                  {(e) => (
                    <SetRow
                      title={e.message}
                      hint={[
                        t("sys.problem_on", { page: e.page }),
                        ago(e.last_at),
                        e.count > 1 ? t("sys.problem_times", { n: e.count }) : "",
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                      words={t("sys.problems")}
                    >
                      <a class="btn sm ghost" href={issueUrl(e)} target="_blank" rel="noreferrer">
                        {t("sys.problem_report")}
                      </a>
                    </SetRow>
                  )}
                </For>
                <Show when={r().audit.length > 0}>
                  <SetRow title={t("sys.audit")} hint={t("sys.audit_h")} wide>
                    <div class="sys-list">
                      <For each={r().audit}>
                        {(a) => {
                          const w = auditWords(a);
                          return (
                            <div class="sys-ev">
                              <span class="meta">{clock(a.at)}</span>
                              <span class="sys-ev-t">
                                <Rich text={w.text} />
                              </span>
                              <Show when={w.rule} fallback={<span class="meta">{a.session}</span>}>
                                {(rule) => <code class="meta">{rule()}</code>}
                              </Show>
                            </div>
                          );
                        }}
                      </For>
                    </div>
                  </SetRow>
                </Show>
                {props.children}
              </More>
            </>
          )}
        </Show>
      </Show>
      <h3 class="sys-h">{t("news.title")}</h3>
      <NewsHistory />
    </div>
  );
}

import {
  createEffect,
  createMemo,
  createSignal,
  For,
  lazy,
  Match,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
} from "solid-js";
import { state } from "../../data";
import { holdWhileRead, queue, resolve, sayOf, snooze } from "../../decisions";
import { age, projectName } from "../../format";
import type { Decision } from "../../gen/Decision";
import { say, t } from "../../i18n";
import { Code } from "../../rich";
import { navigate } from "../../router";
import { Icon, ProviderLogo } from "../../shell/Icon";
import { anyMergeOf, MergeAsk } from "../backlog/MergeAsk";
import { QuotaBars, subscriptionLines } from "../shared/QuotaBars";
import { answer, Choices } from "./Answers";
import { openDecision, setOpenDecision } from "./openDecision";

const [editing, setEditing] = createSignal(false);
const [edited, setEdited] = createSignal<string | null>(null);

const ProposalEditor = lazy(() => import("./ProposalEditor"));

const short = (name: string) => name.split(" :")[0]?.split(" (")[0] ?? name;

function Gauge(props: { name: string }) {
  const a = () => state.accounts.find((x) => x.name === props.name || x.id === props.name);
  const lines = () => {
    const u = a()?.usage;
    return u?.kind === "subscription" ? subscriptionLines(u, "5h", "7d") : [];
  };
  return (
    <div class="gauge">
      <div class="top">
        <span>
          <ProviderLogo provider={a()?.provider ?? ""} /> {props.name}
        </span>
      </div>
      <QuotaBars lines={lines()} />
    </div>
  );
}

/** Whether a question only repeats the title of its decision, already shown whole above it. */
const titled = (d: Decision, text: string): boolean => sayOf(d, text).trim() === sayOf(d, d.title).trim();

function Body(props: { d: Decision }) {
  const d = () => props.d.detail;
  return (
    <Switch>
      <Match
        when={d().kind === "delivery" ? (d() as Extract<Decision["detail"], { kind: "delivery" }>) : null}
      >
        {(x) => (
          <>
            <ul class="proofs">
              <For each={x().proofs}>
                {(p) => (
                  <li>
                    <span class="ok">✓</span>
                    {p.label}
                    <Show when={p.secs}>
                      <span class="num">
                        {p.secs && p.secs >= 60
                          ? `${Math.floor(p.secs / 60)} min ${String(p.secs % 60).padStart(2, "0")}`
                          : `${p.secs} s`}
                      </span>
                    </Show>
                  </li>
                )}
              </For>
            </ul>
            <div class="note">
              <Icon name="alert" />
              <span>{t("drawer.irreversible")}</span>
            </div>
          </>
        )}
      </Match>
      <Match when={d().kind === "scoping" ? (d() as Extract<Decision["detail"], { kind: "scoping" }>) : null}>
        {(x) => (
          <For each={x().questions}>
            {(q, k) => <Choices d={props.d} k={k()} q={q} bare={k() === 0 && titled(props.d, q.text)} />}
          </For>
        )}
      </Match>
      <Match when={d().kind === "budget" ? (d() as Extract<Decision["detail"], { kind: "budget" }>) : null}>
        {(x) => <For each={x().accounts}>{(name) => <Gauge name={name} />}</For>}
      </Match>
      <Match when={d().kind === "drift" ? (d() as Extract<Decision["detail"], { kind: "drift" }>) : null}>
        {(x) => (
          <>
            <p style="margin:0 0 10px">{t("drawer.levers")}</p>
            <For each={x().levers}>
              {(l, i) => (
                <div class="lever">
                  <span>
                    {say(l.label)}
                    <br />
                    <small>{say(l.note)}</small>
                  </span>
                  <button
                    class="btn sm"
                    classList={{ primary: i() === 0 }}
                    type="button"
                    onClick={() => {
                      resolve([props.d], l.label);
                      setOpenDecision(null);
                    }}
                  >
                    {say(l.result)}
                  </button>
                </div>
              )}
            </For>
          </>
        )}
      </Match>
      <Match when={d().kind === "trust" ? (d() as Extract<Decision["detail"], { kind: "trust" }>) : null}>
        {(x) => (
          <>
            <p style="margin:0 0 8px">{t("drawer.trust_intro", { n: x().streak.length })}</p>
            <div class="trust">
              <For each={x().streak}>{() => <i />}</For>
            </div>
            <ul class="proofs">
              <For each={x().points}>
                {(p) => (
                  <li>
                    <span class="ok">✓</span>
                    {p}
                  </li>
                )}
              </For>
            </ul>
            <div class="note">
              <Icon name="alert" />
              <span>{x().note}</span>
            </div>
          </>
        )}
      </Match>
      <Match
        when={d().kind === "question" ? (d() as Extract<Decision["detail"], { kind: "question" }>) : null}
      >
        {(x) => <Choices d={props.d} k={0} q={x().question} bare={titled(props.d, x().question.text)} />}
      </Match>
      <Match when={d().kind === "notice" ? (d() as Extract<Decision["detail"], { kind: "notice" }>) : null}>
        {(x) => (
          <>
            <p style="margin:0 0 10px">{say(x().text)}</p>
            <Show when={x().download}>
              {(href) => (
                <a class="btn sm" href={href()} download="">
                  <Icon name="file" />
                  {x().file?.split("/").pop()}
                </a>
              )}
            </Show>
          </>
        )}
      </Match>
      <Match
        when={d().kind === "permission" ? (d() as Extract<Decision["detail"], { kind: "permission" }>) : null}
      >
        {(x) => (
          <>
            <pre class="code">$ {x().command}</pre>
            <Show when={editing() && x().proposal != null}>
              <Suspense>
                <ProposalEditor text={x().proposal ?? ""} onChange={setEdited} />
              </Suspense>
            </Show>
            <div class="note">
              <Icon name="alert" />
              <span>{x().note}</span>
            </div>
          </>
        )}
      </Match>
    </Switch>
  );
}

/** Side drawer (full screen on a phone): its content depends on the kind of decision. */
export default function Drawer() {
  const decision = createMemo(() => queue().find((d) => d.id === openDecision()));
  holdWhileRead(() => {
    const d = decision();
    return d ? [d] : [];
  });
  const [sendingBack, setSendingBack] = createSignal(false);
  const [note, setNote] = createSignal("");
  let primary: HTMLButtonElement | undefined;

  createEffect(() => {
    if (openDecision() && !decision()) setOpenDecision(null);
  });
  createEffect(() => {
    if (decision()) {
      setSendingBack(false);
      setNote("");
      setEditing(false);
      setEdited(null);
      queueMicrotask(() => primary?.focus());
    }
  });
  const close = () => setOpenDecision(null);
  const proposal = () => {
    const detail = decision()?.detail;
    return detail?.kind === "permission" ? (detail.proposal ?? null) : null;
  };
  const onKey = (e: KeyboardEvent) => {
    const typing =
      e.target instanceof HTMLElement && (e.target.isContentEditable || e.target.tagName === "TEXTAREA");
    if (e.key === "e" && proposal() !== null && !typing && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      setEdited(proposal());
      setEditing(true);
    }
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));
  const objective = () => state.objectives.find((o) => o.id === decision()?.objective);
  const dot = () => state.projects.find((p) => p.id === decision()?.project);

  return (
    <div class="drawer-scrim" hidden={!decision()} onClick={(e) => e.target === e.currentTarget && close()}>
      <aside class="drawer" role="dialog" aria-label={t("drawer.aria")}>
        <Show when={decision()}>
          {(d) => (
            <>
              <div class="dr-h">
                <Show when={dot()}>{(p) => <span class={`pdot p${p().color}`} />}</Show>
                <span>
                  {d().project ? projectName(d().project ?? "") : t("drawer.all_projects")}
                  {objective() ? ` · ${short(objective()?.name ?? "")}` : ""}
                </span>
                <span class="sp" />
                <span class="muted">{t("drawer.ago", { age: age(d().created_at) || t("drawer.now") })}</span>
                <button class="btn ghost icon sm" type="button" title={t("drawer.close")} onClick={close}>
                  <Icon name="x" />
                </button>
              </div>
              <Show when={anyMergeOf(d())} keyed>
                {(m) => (
                  <>
                    <div class="dr-b">
                      <MergeAsk
                        d={d()}
                        m={m}
                        onAnswer={(choice, note) => {
                          resolve([d()], choice, note);
                          close();
                        }}
                      />
                    </div>
                    <div class="dr-f">
                      <button
                        class="btn ghost"
                        type="button"
                        onClick={() => {
                          snooze([d()]);
                          close();
                        }}
                      >
                        {t("queue.later")}
                      </button>
                    </div>
                  </>
                )}
              </Show>
              <Show when={!anyMergeOf(d())}>
                <div class="dr-b">
                  <h3 class="title2" title={sayOf(d(), d().title)}>
                    <Code text={sayOf(d(), d().title)} />
                  </h3>
                  <Show when={sayOf(d(), d().context).trim() !== sayOf(d(), d().title).trim()}>
                    <p class="lead">{sayOf(d(), d().context)}</p>
                  </Show>
                  <Body d={d()} />
                  <Show when={sendingBack()}>
                    <textarea
                      name="note"
                      class="note"
                      rows="3"
                      placeholder={t("drawer.send_back_note")}
                      value={note()}
                      onInput={(e) => setNote(e.currentTarget.value)}
                      ref={(el) => queueMicrotask(() => el.focus())}
                    />
                  </Show>
                </div>
                <div class="dr-f">
                  <Show
                    when={sendingBack()}
                    fallback={
                      <>
                        <button
                          class="btn primary"
                          type="button"
                          ref={primary}
                          onClick={() => {
                            if (editing()) resolve([d()], "edited", null, edited());
                            else if (d().kind === "scoping" || d().kind === "question") answer(d());
                            else resolve([d()]);
                            close();
                          }}
                        >
                          {editing() ? t("drawer.edit_save") : say(d().action)}
                        </button>
                        <Show when={proposal() !== null && !editing()}>
                          <button
                            class="btn"
                            type="button"
                            onClick={() => {
                              setEdited(proposal());
                              setEditing(true);
                            }}
                          >
                            {t("drawer.edit", { n: (proposal() ?? "").split("\n").length })}
                          </button>
                        </Show>
                        <Show when={d().kind === "delivery"}>
                          <button class="btn" type="button" onClick={() => setSendingBack(true)}>
                            {t("drawer.send_back")}
                          </button>
                          <a
                            class="btn"
                            href="/pull-requests"
                            onClick={(e) => {
                              e.preventDefault();
                              close();
                              navigate("/pull-requests");
                            }}
                          >
                            {t("drawer.see_delivery")}
                          </a>
                        </Show>
                        <Show when={d().kind !== "drift"}>
                          <button
                            class="btn ghost"
                            type="button"
                            onClick={() => {
                              snooze([d()]);
                              close();
                            }}
                          >
                            {t("queue.later")}
                          </button>
                        </Show>
                      </>
                    }
                  >
                    <button
                      class="btn primary"
                      type="button"
                      disabled={!note().trim()}
                      onClick={() => {
                        resolve([d()], "send_back", note().trim());
                        close();
                      }}
                    >
                      {t("drawer.send_back_go")}
                    </button>
                  </Show>
                </div>
              </Show>
            </>
          )}
        </Show>
      </aside>
    </div>
  );
}

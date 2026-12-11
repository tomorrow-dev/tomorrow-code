import { createEffect, createSignal, For, lazy, onCleanup, onMount, Show, Suspense } from "solid-js";
import { ask, send } from "../../data";
import type { Answer } from "../../gen/Answer";
import type { RuleScope } from "../../gen/RuleScope";
import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { Markdown } from "./Markdown";
import { front, isRule, step } from "./permQueue";

const ProposalEditor = lazy(() => import("../view/ProposalEditor"));

const SCOPES: RuleScope[] = ["localSettings", "userSettings", "session"];

/**
 * The calls and plans that wait, one at a time: `n of N`, ← and → move between them. The proposed rule is
 * edited in place and kept in the scope chosen; `e` rewrites the text an edit proposes before allowing it.
 */
export function PermissionCard(props: { d: SessionDetail }) {
  const [done, setDone] = createSignal<string[]>([]);
  const [text, setText] = createSignal("");
  const [noting, setNoting] = createSignal(false);
  const open = () => props.d.permissions.filter((p) => !done().includes(p.id));
  const [chosen, setChosen] = createSignal<string | null>(null);
  const at = () => front(open(), chosen());
  const current = () => open()[at()];
  const move = (by: number) => setChosen(step(open(), at(), by));
  const [rule, setRule] = createSignal("");
  const [scope, setScope] = createSignal<RuleScope>("localSettings");
  const [edited, setEdited] = createSignal<string | null>(null);
  createEffect(() => {
    setRule(current()?.rule ?? "");
    setEdited(null);
  });
  /** The answers of the request in front, in order: the keys 1, 2, 3… pick them, as in Claude Code. */
  const choices = (): { label: string; run: () => void }[] => {
    const p = current();
    if (!p) return [];
    if (p.kind === "enter_plan")
      return [
        { label: t("session.perm.enter"), run: () => answer(p.id, { type: "allow" }) },
        { label: t("session.perm.decline"), run: () => deny(p.id) },
      ];
    if (p.kind === "delegation")
      return [
        { label: t("session.perm.hand_off"), run: () => void handOff(p.id, p.intention ?? p.summary) },
        { label: t("session.perm.here"), run: () => deny(p.id) },
      ];
    if (p.kind === "exit_plan")
      return [
        {
          label: t("session.perm.edits"),
          run: () => answer(p.id, { type: "allow_in", mode: "acceptEdits" }),
        },
        { label: t("session.perm.manual"), run: () => answer(p.id, { type: "allow_in", mode: "default" }) },
        { label: t("session.perm.keep"), run: () => (noting() ? deny(p.id) : setNoting(true)) },
      ];
    if (edited() !== null) return [{ label: t("session.perm.edit_save"), run: () => saveEdit(p.id) }];
    return [
      { label: t("session.perm.yes"), run: () => answer(p.id, { type: "allow" }) },
      ...(p.rule && !p.irreversible ? [{ label: t("session.perm.always"), run: () => always(p.id) }] : []),
      ...(p.proposal != null
        ? [
            {
              label: t("session.perm.edit", { n: lines(p.proposal) }),
              run: () => setEdited(p.proposal ?? ""),
            },
          ]
        : []),
      { label: t("session.perm.no"), run: () => deny(p.id) },
    ];
  };
  /** A field being typed in keeps its keys, save the input of the session while it is empty. */
  const typing = (el: HTMLElement) =>
    el.isContentEditable ||
    ["INPUT", "SELECT"].includes(el.tagName) ||
    (el.tagName === "TEXTAREA" && ((el as HTMLTextAreaElement).value !== "" || !el.closest(".cmp")));
  const onKey = (e: KeyboardEvent) => {
    const el = e.target as HTMLElement;
    if (typing(el) || e.ctrlKey || e.metaKey || e.altKey) return;
    const pick = /^[1-9]$/.test(e.key) ? choices()[Number(e.key) - 1] : undefined;
    if (pick) {
      e.preventDefault();
      return pick.run();
    }
    if (el.tagName === "TEXTAREA") return;
    const p = current();
    if (e.key === "e" && p?.proposal != null && edited() === null && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      setEdited(p.proposal);
    } else if (open().length < 2) return;
    else if (e.key === "ArrowLeft") move(-1);
    else if (e.key === "ArrowRight") move(1);
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));
  const answer = (id: string, a: Answer) => {
    void send({ cmd: "session", session: props.d.head.id, command: { type: "permission", id, answer: a } });
    setDone([...done(), id]);
    setChosen(null);
    setText("");
    setNoting(false);
  };
  const deny = (id: string) => answer(id, { type: "deny", instruction: text().trim() || null });
  const always = (id: string) => {
    const r = rule().trim();
    if (!isRule(r)) return toast(t("session.perm.bad_rule"), { ms: 4000 });
    void send({
      cmd: "session",
      session: props.d.head.id,
      command: { type: "remember", rule: r, scope: scope() },
    });
    toast(
      t(scope() === "session" ? "session.perm.remembered_session" : "session.perm.remembered", { rule: r }),
    );
    answer(id, { type: "allow" });
  };
  const saveEdit = (id: string) => {
    const text = edited();
    if (text === null) return;
    void send({
      cmd: "resolve_decision",
      id: `${props.d.head.id}/${id}`,
      choice: null,
      note: null,
      edited: text,
    });
    setDone([...done(), id]);
    setChosen(null);
    setEdited(null);
  };
  /** Files the task as autonomous work, then lets the model know; a refusal keeps it here. */
  const handOff = async (id: string, intention: string) => {
    setDone([...done(), id]);
    const reply = await ask({
      cmd: "intent",
      text: intention,
      project: props.d.head.project || null,
      autonomous: true,
    });
    const filed = reply?.reply === "framing";
    toast(t(filed ? "session.perm.handed_off" : "session.perm.hand_off_failed"), { error: !filed });
    answer(id, filed ? { type: "allow" } : { type: "deny", instruction: null });
  };
  const lines = (text: string) => text.split("\n").length;
  return (
    <Show when={current()}>
      {(p) => (
        <div class="ask-form perm" classList={{ irreversible: p().irreversible }} role="group">
          <b>
            {p().kind === "enter_plan"
              ? t("session.perm.enter_title")
              : p().kind === "exit_plan"
                ? t("session.perm.exit_title")
                : p().kind === "delegation"
                  ? t("session.perm.delegate_title")
                  : t("session.perm.ask_title", { tool: p().tool })}
            <Show when={open().length > 1}>
              <span class="muted"> · {t("session.perm.of", { n: at() + 1, total: open().length })}</span>
              <button class="btn" type="button" aria-label={t("session.perm.prev")} onClick={() => move(-1)}>
                ←
              </button>
              <button class="btn" type="button" aria-label={t("session.perm.next")} onClick={() => move(1)}>
                →
              </button>
            </Show>
            <Show when={p().agent}>{(a) => <span class="muted"> · {a()}</span>}</Show>
          </b>
          <Show when={p().kind === "call"}>
            <code>{p().summary}</code>
            <span class="muted">{p().reason}</span>
            <Show when={p().caution}>
              {(c) => (
                <span classList={{ bad: p().irreversible }}>
                  {p().irreversible ? `${t("session.perm.irreversible")} · ` : ""}
                  {c()}
                </span>
              )}
            </Show>
            <Show when={p().rule && !p().irreversible}>
              <div class="perm-rule">
                <input
                  name="rule"
                  class="input"
                  value={rule()}
                  spellcheck={false}
                  aria-label={t("session.perm.rule")}
                  onInput={(e) => setRule(e.currentTarget.value)}
                  onKeyDown={(e) => e.key === "Enter" && always(p().id)}
                />
                <select
                  name="scope"
                  class="select"
                  aria-label={t("session.perm.scope")}
                  value={scope()}
                  onChange={(e) => setScope(e.currentTarget.value as RuleScope)}
                >
                  <For each={SCOPES}>{(s) => <option value={s}>{t(`session.perm.scope.${s}`)}</option>}</For>
                </select>
              </div>
            </Show>
            <Show when={edited() !== null}>
              <Suspense>
                <ProposalEditor text={p().proposal ?? ""} onChange={setEdited} />
              </Suspense>
            </Show>
          </Show>
          <Show when={p().kind === "exit_plan"}>
            <Markdown class="plan" text={p().plan ?? t("session.perm.noplan")} />
          </Show>
          <Show when={p().kind === "delegation"}>
            <strong>{p().summary}</strong>
            <span>{p().reason}</span>
            <span class="muted">{t("session.perm.delegate_note")}</span>
          </Show>
          <div class="ask-options">
            <For each={choices()}>
              {(c, i) => (
                <button class="btn" type="button" onClick={c.run}>
                  <kbd>{i() + 1}</kbd>
                  {c.label}
                </button>
              )}
            </For>
          </div>
          <Show when={noting()}>
            <input
              name="note"
              class="input"
              value={text()}
              placeholder={p().kind === "exit_plan" ? t("session.perm.comment") : t("session.perm.instead")}
              onInput={(e) => setText(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Enter" && deny(p().id)}
            />
          </Show>
        </div>
      )}
    </Show>
  );
}

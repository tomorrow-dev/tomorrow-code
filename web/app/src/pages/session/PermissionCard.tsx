import { createSignal, onCleanup, onMount, Show } from "solid-js";
import { send } from "../../data";
import type { Answer } from "../../gen/Answer";
import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { Markdown } from "./Markdown";
import { front, step } from "./permQueue";

/** The calls and plans that wait, one at a time: `n of N`, ← and → move between them; the letters are those of the terminal. */
export function PermissionCard(props: { d: SessionDetail }) {
  const [done, setDone] = createSignal<string[]>([]);
  const [text, setText] = createSignal("");
  const [noting, setNoting] = createSignal(false);
  const open = () => props.d.permissions.filter((p) => !done().includes(p.id));
  const [chosen, setChosen] = createSignal<string | null>(null);
  const at = () => front(open(), chosen());
  const current = () => open()[at()];
  const move = (by: number) => setChosen(step(open(), at(), by));
  const onKey = (e: KeyboardEvent) => {
    const el = e.target as HTMLElement;
    if (open().length < 2 || ["INPUT", "TEXTAREA"].includes(el.tagName) || el.isContentEditable) return;
    if (e.key === "ArrowLeft") move(-1);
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
  return (
    <Show when={current()}>
      {(p) => (
        <div class="ask-form perm" classList={{ irreversible: p().irreversible }}>
          <b>
            {p().kind === "enter_plan"
              ? t("session.perm.enter_title")
              : p().kind === "exit_plan"
                ? t("session.perm.exit_title")
                : p().tool}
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
              <span class="muted">
                {t("session.perm.rule")} : <code>{p().rule}</code>
              </span>
            </Show>
          </Show>
          <Show when={p().kind === "exit_plan"}>
            <Markdown class="plan" text={p().plan ?? t("session.perm.noplan")} />
          </Show>
          <div class="ask-options">
            <Show when={p().kind === "call"}>
              <button class="btn" type="button" onClick={() => answer(p().id, { type: "allow" })}>
                {t("session.perm.yes")}
              </button>
            </Show>
            <Show when={p().kind === "enter_plan"}>
              <button class="btn" type="button" onClick={() => answer(p().id, { type: "allow" })}>
                {t("session.perm.enter")}
              </button>
            </Show>
            <Show when={p().kind === "exit_plan"}>
              <button
                class="btn"
                type="button"
                onClick={() => answer(p().id, { type: "allow_in", mode: "acceptEdits" })}
              >
                {t("session.perm.edits")}
              </button>
              <button
                class="btn"
                type="button"
                onClick={() => answer(p().id, { type: "allow_in", mode: "default" })}
              >
                {t("session.perm.manual")}
              </button>
            </Show>
            <button
              class="btn"
              type="button"
              onClick={() => (p().kind === "enter_plan" || noting() ? deny(p().id) : setNoting(true))}
            >
              {p().kind === "enter_plan"
                ? t("session.perm.decline")
                : p().kind === "exit_plan"
                  ? t("session.perm.keep")
                  : t("session.perm.no")}
            </button>
          </div>
          <Show when={noting()}>
            <input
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

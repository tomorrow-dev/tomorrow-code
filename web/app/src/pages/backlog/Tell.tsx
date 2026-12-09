import { createEffect, createSignal, For, onCleanup, Show } from "solid-js";
import { send, state } from "../../data";
import { queue, resolve, SIMPLE_KINDS, snooze } from "../../decisions";
import { projectName } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import { type Key, t } from "../../i18n";
import { project } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { setOpenDecision } from "../view/openDecision";
import { backlogStamp, bumpBacklog, loadBacklog } from "./backlog";
import { setTellAsked, tellAsked } from "./keys";
import { type Context, designate, type Plan, parse, plan } from "./tell";
import "./backlog.css";

const UNDO_MS = 8000;
const STATUSES: BacklogStatus[] = ["proposed", "todo", "doing", "test", "done", "blocked"];

const items = async (): Promise<BacklogItem[]> => {
  const loaded = await loadBacklog({ p: "", v: backlogStamp() });
  return loaded && loaded !== "error" ? loaded.items : [];
};

/** The form of one item: its title and its stage, for what a sentence would say badly. */
function Detail(props: { item: BacklogItem; close: () => void }) {
  const [title, setTitle] = createSignal(props.item.title);
  const [status, setStatus] = createSignal<BacklogStatus>(props.item.status);
  const save = async (e: Event) => {
    e.preventDefault();
    const was = props.item;
    const cmds = [
      ...(title().trim() && title().trim() !== was.title
        ? [{ cmd: "backlog_rename" as const, id: was.id, title: title().trim() }]
        : []),
      ...(status() !== was.status
        ? [{ cmd: "backlog_set_status" as const, id: was.id, status: status() }]
        : []),
    ];
    props.close();
    for (const cmd of cmds) await send(cmd);
    bumpBacklog();
    toast(t("tell.saved"), {
      ms: UNDO_MS,
      undo: () => {
        void (async () => {
          await send({ cmd: "backlog_rename", id: was.id, title: was.title });
          await send({ cmd: "backlog_set_status", id: was.id, status: was.status });
          bumpBacklog();
          toast(t("tell.undone"));
        })();
      },
    });
  };
  return (
    <div class="scrim" onClick={props.close}>
      <form
        class="palette tell-sheet"
        role="dialog"
        aria-modal="true"
        aria-label={t("tell.detail")}
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => void save(e)}
      >
        <label class="field">
          <span>{t("tell.title")}</span>
          <input class="input" type="text" value={title()} onInput={(e) => setTitle(e.currentTarget.value)} />
        </label>
        <label class="field">
          <span>{t("tell.status")}</span>
          <select
            class="input"
            value={status()}
            onChange={(e) => setStatus(e.currentTarget.value as BacklogStatus)}
          >
            <For each={STATUSES}>{(s) => <option value={s}>{t(`tell.st_${s}` as Key)}</option>}</For>
          </select>
        </label>
        <div class="tell-actions">
          <button class="btn sm" type="button" onClick={props.close}>
            {t("tell.cancel")}
          </button>
          <button class="btn sm primary" type="submit">
            {t("tell.save")}
          </button>
        </div>
      </form>
    </div>
  );
}

/** What the bar is about to do, listed, before a deletion or an action on several items. */
function Preview(props: { plan: Plan; go: () => void; close: () => void }) {
  const message = () => t(props.plan.message.key, props.plan.message.vars);
  return (
    <div class="scrim" onClick={props.close}>
      <div
        class="palette tell-sheet"
        role="dialog"
        aria-modal="true"
        aria-label={t("tell.preview", { message: message() })}
        onClick={(e) => e.stopPropagation()}
      >
        <p>
          <b>{t("tell.preview", { message: message() })}</b>
        </p>
        <ul class="tell-list">
          <For each={props.plan.preview}>{(line) => <li>{line}</li>}</For>
        </ul>
        <div class="tell-actions">
          <button class="btn sm" type="button" onClick={props.close}>
            {t("tell.cancel")}
          </button>
          <button class="btn sm primary" type="button" onClick={props.go}>
            {t("tell.confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** The "Dis-moi" bar: a sentence, typed or spoken, creates, reorders, pauses, deletes or answers. */
export default function Tell() {
  const [text, setText] = createSignal("");
  const [pending, setPending] = createSignal<Plan | null>(null);
  const [detail, setDetail] = createSignal<BacklogItem | null>(null);
  const [heard, setHeard] = createSignal<number | null>(null);
  let stopListening: (() => void) | null = null;
  onCleanup(() => stopListening?.());

  const act = async (p: Plan) => {
    setPending(null);
    if (!(await p.run())) return;
    bumpBacklog();
    toast(t(p.message.key, p.message.vars), {
      ms: UNDO_MS,
      undo: () => {
        void p.undo().then(() => {
          bumpBacklog();
          toast(t("tell.undone"));
        });
      },
    });
  };

  const say = async (sentence: string) => {
    const said = parse(sentence);
    if (!said) return void (sentence.trim() && toast(t("tell.unknown"), { error: true }));
    setText("");
    if (said.verb === "yes" || said.verb === "later") {
      const [first] = queue();
      if (!first) return void toast(t("tell.nothing_waiting"));
      if (said.verb === "later") snooze([first]);
      else if (SIMPLE_KINDS.has(first.kind)) resolve([first]);
      else setOpenDecision(first.id);
      return;
    }
    const all = await items();
    const ctx: Context = {
      items: all,
      projects: state.projects.map((p) => ({ id: p.id, name: projectName(p.id) })),
      scope: project()
        ? (state.projects.find((p) => p.id === project() || projectName(p.id) === project())?.id ?? "")
        : "",
      send,
      reload: items,
    };
    if (said.verb === "detail") {
      const [found] = designate(said.rest, all);
      if (found) setDetail(found);
      else toast(t("tell.none", { text: said.rest }), { error: true });
      return;
    }
    const made = plan(said, ctx);
    if ("refusal" in made) {
      toast(t(made.refusal, made.vars), { error: true });
      return;
    }
    if (made.preview.length > 0) setPending(made);
    else await act(made);
  };

  /** A sentence the palette did not recognize comes here. */
  createEffect(() => {
    const asked = tellAsked();
    if (asked) {
      setTellAsked(null);
      void say(asked);
    }
  });

  const speak = async () => {
    if (stopListening) {
      stopListening();
      return;
    }
    const a = await import("../view/assist");
    stopListening = a.listen({
      text: (s) => setText((now) => `${now} ${s}`.trim()),
      tick: setHeard,
      end: () => {
        stopListening = null;
        setHeard(null);
        if (text().trim()) void say(text());
      },
    });
  };
  const canSpeak = "SpeechRecognition" in window || "webkitSpeechRecognition" in window;

  return (
    <>
      <form
        class="tell"
        role="search"
        aria-label={t("tell.label")}
        onSubmit={(e) => {
          e.preventDefault();
          void say(text());
        }}
      >
        <input
          class="input"
          type="text"
          value={heard() === null ? text() : t("tell.listening", { n: heard() ?? 0 })}
          placeholder={t("tell.placeholder")}
          aria-label={t("tell.label")}
          onInput={(e) => setText(e.currentTarget.value)}
        />
        <Show when={canSpeak}>
          <button
            class={`ib ${heard() === null ? "" : "on"}`}
            type="button"
            title={t("tell.mic")}
            aria-label={t("tell.mic")}
            onClick={() => void speak()}
          >
            <Icon name="mic" />
          </button>
        </Show>
        <button class="btn sm primary" type="submit" title={t("tell.send")}>
          <Icon name="up" />
        </button>
      </form>
      <Show when={pending()}>
        {(p) => <Preview plan={p()} go={() => void act(p())} close={() => setPending(null)} />}
      </Show>
      <Show when={detail()}>{(d) => <Detail item={d()} close={() => setDetail(null)} />}</Show>
    </>
  );
}

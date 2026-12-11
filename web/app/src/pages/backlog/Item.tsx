import { createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { ask, send, state } from "../../data";
import { AgentLine } from "../../doing/Agent";
import { itemOfTicket, workingOn } from "../../doing/rules";
import { ago } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import { type Key, t } from "../../i18n";
import { href, navigate } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { plainText } from "../session/md";
import { Dot, dayLabel } from "./List";
import { dueOf, GROUPS, groupOf } from "./rows";
import { story } from "./story";

const SHOTS = [
  { id: "before", label: "kb.before" },
  { id: "after", label: "kb.after" },
] as const;

/** The statuses the person sets by hand: what they say, not what is stored. */
const SETTABLE: { id: BacklogStatus; label: Key }[] = [
  { id: "todo", label: "wl.next" },
  { id: "doing", label: "wl.doing" },
  { id: "blocked", label: "wl.blocked" },
  { id: "done", label: "wl.done" },
];

const SWIPE_PX = 80;

/** One item without leaving the list: where it stands, what happened in sentences, the decision it waits for. */
export default function Item(props: {
  item: BacklogItem;
  items: BacklogItem[];
  milestone?: BacklogMilestone;
  close: () => void;
  changed: () => void;
}) {
  const item = () => props.item;
  const group = () => GROUPS.find((g) => g.id === groupOf(item())) as (typeof GROUPS)[number];
  const due = () => dueOf(item(), props.milestone);
  const lines = createMemo(() => story(item(), props.items));
  const [pick, setPick] = createSignal(0);
  const [comment, setComment] = createSignal("");
  const [busy, setBusy] = createSignal(false);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape" && !e.defaultPrevented) props.close();
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));

  /** Runs a change, then offers to take it back. */
  const edit = async (what: string, run: () => Promise<boolean>, back: () => Promise<unknown>) => {
    if (!(await run())) return;
    props.changed();
    toast(what, {
      undo: () => {
        void back().then(() => {
          props.changed();
          toast(t("kb.undone"));
        });
      },
    });
  };
  const setStatus = (to: BacklogStatus) => {
    const was = item().status;
    if (to === was) return Promise.resolve();
    return edit(
      t("wi.moved", {
        title: item().title,
        to: t(GROUPS.find((g) => g.id === statusGroup(to))?.label ?? "wl.next"),
      }),
      () => send({ cmd: "backlog_set_status", id: item().id, status: to }),
      () => send({ cmd: "backlog_set_status", id: item().id, status: was }),
    );
  };
  const statusGroup = (s: BacklogStatus) => groupOf({ ...item(), status: s });
  const rename = (title: string) => {
    const was = item().title;
    const next = title.trim();
    if (!next || next === was) return;
    void edit(
      t("tell.saved"),
      () => send({ cmd: "backlog_rename", id: item().id, title: next }),
      () => send({ cmd: "backlog_rename", id: item().id, title: was }),
    );
  };
  const setDue = (day: string) => {
    const was = item().fields.due ?? "";
    if (day === was) return;
    const apply = (v: string) =>
      send({
        cmd: "backlog_set_fields",
        project: item().project,
        id: item().id,
        set: v ? { due: v } : {},
        unset: v ? [] : ["due"],
      });
    void edit(
      t("tell.saved"),
      () => apply(day),
      () => apply(was),
    );
  };
  /** One place up or down among the items of its project. */
  const move = (by: -1 | 1) => {
    const own = props.items.filter((i) => i.project === item().project);
    const at = own.findIndex((i) => i.id === item().id);
    const next = own[at + by];
    const prev = own[at - by];
    if (!next) return;
    const to = by < 0 ? { before: next.id, after: null } : { before: null, after: next.id };
    const back = prev
      ? by < 0
        ? { before: prev.id, after: null }
        : { before: null, after: prev.id }
      : { before: own[at + by]?.id ?? null, after: null };
    void edit(
      t("kb.reordered", { title: item().title }),
      () => send({ cmd: "backlog_move", id: item().id, ...to }),
      () => send({ cmd: "backlog_move", id: item().id, ...back }),
    );
  };
  const remove = () =>
    edit(
      t("tell.removed", { what: item().title }),
      () => send({ cmd: "backlog_remove", id: item().id }),
      () => send({ cmd: "backlog_restore", project: item().project, id: item().id }),
    ).then(props.close);

  /** The two answers of a decision: what each one does is said under it. */
  const options = (): { title: Key; says: Key; run: () => Promise<unknown> }[] => {
    const was = item().status;
    if (group().id === "ideas")
      return [
        { title: "wi.idea_yes", says: "wi.idea_yes_says", run: () => setStatus("todo") },
        {
          title: "wi.idea_no",
          says: "wi.idea_no_says",
          run: () => remove(),
        },
      ];
    return [
      { title: "wi.review_yes", says: "wi.review_yes_says", run: () => setStatus("done") },
      {
        title: "wi.review_no",
        says: "wi.review_no_says",
        run: () => setStatus(was === "test" ? "doing" : was),
      },
    ];
  };
  const decides = () => group().id === "ideas" || group().id === "review";
  const sayOk = async () => {
    setBusy(true);
    await options()[pick()]?.run();
    setBusy(false);
    props.close();
  };

  const say = async (e: Event) => {
    e.preventDefault();
    const text = comment().trim();
    if (!text) return;
    setComment("");
    const reply = await ask({
      cmd: "intent",
      text: `${item().title}: ${text}`,
      project: item().project,
      autonomous: null,
    });
    if (!reply) return toast(t("wi.error"), { error: true });
    toast(t("wi.sent"));
    if (reply.reply === "started") navigate(`/session?s=${reply.session}`);
  };

  let swipe = 0;
  return (
    <>
      <div class="wi-scrim" onClick={props.close} />
      <aside class="wi" role="dialog" aria-label={plainText(item().title)} data-chrome>
        <div
          class="wi-grab"
          aria-hidden="true"
          onTouchStart={(e) => {
            swipe = e.touches[0]?.clientY ?? 0;
          }}
          onTouchEnd={(e) => {
            if ((e.changedTouches[0]?.clientY ?? 0) - swipe > SWIPE_PX) props.close();
          }}
        />
        <header class="wi-head">
          <Dot kind={group().dot} />
          <input
            class="wi-title"
            type="text"
            aria-label={t("tell.title")}
            value={plainText(item().title)}
            onChange={(e) => rename(e.currentTarget.value)}
          />
          <button
            class="btn ghost icon sm"
            type="button"
            title={t("wk.close")}
            aria-label={t("wk.close")}
            onClick={props.close}
          >
            <Icon name="x" />
          </button>
        </header>
        <div class="wi-body">
          <dl class="wi-props">
            <dt>{t("wi.status")}</dt>
            <dd>
              <select
                class="wi-select"
                aria-label={t("wi.status")}
                value={item().status}
                onChange={(e) => void setStatus(e.currentTarget.value as BacklogStatus)}
              >
                <Show when={!SETTABLE.some((s) => s.id === item().status)}>
                  <option value={item().status}>{t(group().label)}</option>
                </Show>
                <For each={SETTABLE}>{(s) => <option value={s.id}>{t(s.label)}</option>}</For>
              </select>
            </dd>
            <dt>{t("wi.who")}</dt>
            <dd>{item().assignee === "agent" ? t("wl.agent") : t("wl.you")}</dd>
            <Show when={props.milestone}>
              {(m) => (
                <>
                  <dt>{t("wi.milestone")}</dt>
                  <dd class="wi-clip">{m().title}</dd>
                </>
              )}
            </Show>
            <dt>{t("wi.expected")}</dt>
            <dd>
              <input
                class="wi-date"
                type="date"
                aria-label={t("wi.expected")}
                value={due() ?? ""}
                onChange={(e) => setDue(e.currentTarget.value)}
              />
              <Show when={due() && !item().fields.due}>
                <small class="muted">{t("wi.from_milestone", { date: dayLabel(due() as string) })}</small>
              </Show>
            </dd>
          </dl>

          <Show when={decides()}>
            <section class="wi-decision" aria-label={t("wi.decision")}>
              <span class="wi-pill">{t(group().label)}</span>
              <h3>{t(group().id === "ideas" ? "wi.idea_q" : "wi.review_q")}</h3>
              <div class="wi-opts" role="radiogroup">
                <For each={options()}>
                  {(o, i) => (
                    <button
                      class="wi-opt"
                      classList={{ rec: pick() === i() }}
                      type="button"
                      role="radio"
                      aria-checked={pick() === i()}
                      onClick={() => setPick(i())}
                    >
                      <b>{t(o.title)}</b>
                      <small>{t(o.says)}</small>
                    </button>
                  )}
                </For>
              </div>
              <div class="wi-acts">
                <button class="btn primary" type="button" disabled={busy()} onClick={() => void sayOk()}>
                  {t("wi.ok")}
                </button>
                <button class="btn ghost" type="button" onClick={props.close}>
                  {t("wl.later")}
                </button>
              </div>
            </section>
          </Show>

          <section>
            <h3>{t("wi.happened")}</h3>
            <ul class="wi-feed">
              <For each={lines()}>
                {(l, i) => (
                  <li>
                    <span class="wi-tm">{i() === 0 && l.at ? ago(l.at) : ""}</span>
                    <span class="wi-say">{t(l.key, l.vars)}</span>
                  </li>
                )}
              </For>
            </ul>
            <Show when={groupOf(item()) === "ideas" || groupOf(item()) === "next"}>
              <button class="btn sm" type="button" onClick={() => void setStatus("doing")}>
                {t("wi.start")}
              </button>
            </Show>
          </section>

          <Show
            when={
              state.sessions
                .filter((x) => x.project === item().project && itemOfTicket(x.ticket) === item().id)
                .sort((a, b) => b.started_at - a.started_at)[0]
            }
          >
            {(last) => (
              <section class="wk-agents">
                <For each={workingOn(state.sessions, item().project, item().id)}>
                  {(a) => <AgentLine s={a} />}
                </For>
                <a class="btn sm" href={href(`/session?s=${last().id}`)}>
                  {t("doing.open")}
                </a>
              </section>
            )}
          </Show>

          <details class="wi-more">
            <summary>{t("wi.details")}</summary>
            <Show when={item().criteria.length > 0}>
              <ul class="wi-crit">
                <For each={item().criteria}>
                  {(c) => (
                    <li classList={{ ok: c.proof !== null }}>
                      <span class="wi-tick" aria-hidden="true">
                        {c.proof !== null ? <Icon name="check" /> : null}
                      </span>{" "}
                      <span>{c.text}</span>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
            <Show when={item().proof}>
              {(proof) => (
                <div class="kb-shots">
                  <For each={SHOTS.filter((s) => proof()[s.id])}>
                    {(shot) => (
                      <figure>
                        <img
                          loading="lazy"
                          alt={t(shot.label)}
                          src={`/api/backlog/proof?p=${encodeURIComponent(item().project)}&id=${encodeURIComponent(item().id)}&shot=${shot.id}`}
                        />
                        <figcaption class="muted">{t(shot.label)}</figcaption>
                      </figure>
                    )}
                  </For>
                </div>
              )}
            </Show>
            <For each={item().links.filter((l) => l.kind === "preview")}>
              {(l) => (
                <a class="kb-link" href={l.url} target="_blank" rel="noreferrer">
                  {t("kb.preview")}
                </a>
              )}
            </For>
            <div class="wi-tools">
              <button class="btn sm" type="button" onClick={() => move(-1)}>
                {t("wi.up")}
              </button>
              <button class="btn sm" type="button" onClick={() => move(1)}>
                {t("wi.down")}
              </button>
              <button class="btn sm ghost" type="button" onClick={() => void remove()}>
                {t("wi.remove")}
              </button>
            </div>
          </details>
        </div>
        <form class="wi-comment" onSubmit={(e) => void say(e)}>
          <input
            type="text"
            aria-label={t("wi.comment")}
            placeholder={t("wi.comment")}
            value={comment()}
            onInput={(e) => setComment(e.currentTarget.value)}
          />
        </form>
      </aside>
    </>
  );
}

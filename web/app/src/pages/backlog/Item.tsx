import {
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
  onMount,
  Show,
} from "solid-js";
import { ask, send, state } from "../../data";
import { resolve } from "../../decisions";
import { AgentLine } from "../../doing/Agent";
import { itemOfTicket, stepCount, stepDropped, stepName, stepTitle, workingOn } from "../../doing/rules";
import { clock, duration, nowSecs } from "../../format";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import type { BacklogStatus } from "../../gen/BacklogStatus";
import type { Decision } from "../../gen/Decision";
import type { Session } from "../../gen/Session";
import type { SessionDetail } from "../../gen/SessionDetail";
import { type Key, say as sayText, t } from "../../i18n";
import { http } from "../../net";
import { createResource } from "../../resource";
import { href, navigate } from "../../router";
import { Icon } from "../../shell/Icon";
import { ask as prompt, toast } from "../../ui";
import { Panel } from "../../ui/Panel";
import { Progress } from "../../ui/Progress";
import { Markdown } from "../session/Markdown";
import { plainText, readable } from "../session/md";
import { Rich } from "../session/Rich";
import { dayLabel, ProjectTag, StatusIcon } from "./List";
import { legacyMergeOf, MergeAsk, mergeOf } from "./MergeAsk";
import { dueOf, GROUPS, type Group, groupOf, liveStatus } from "./rows";
import { blockedWhy } from "./story";

const SHOT_LABELS = {
  desktop: "kb.desktop",
  mobile: "kb.mobile",
  dark: "kb.dark",
  before: "kb.before",
  after: "kb.after",
} as const;
const SHOT_IDS = Object.keys(SHOT_LABELS) as (keyof typeof SHOT_LABELS)[];

/** The states the person sets by hand, in the words of the board. */
const SETTABLE: { id: BacklogStatus; label: Key }[] = [
  { id: "todo", label: "kb.todo" },
  { id: "doing", label: "kb.doing" },
  { id: "test", label: "wl.review" },
  { id: "blocked", label: "wl.blocked" },
  { id: "done", label: "wl.done" },
];

/** The color of the badge, by group of the board. */
const TONE: Record<Group, string> = {
  turn: "you",
  doing: "run",
  review: "test",
  blocked: "block",
  next: "",
  ideas: "",
  done: "done",
};

/** The criteria shown before « see the others ». */
const CRITERIA = 4;

/** Every answer a decision offers, its recommendation first: a question of the daemon gets each of its choices. */
const choicesOf = (d: Decision): string[] => {
  const options = d.detail.kind === "question" ? d.detail.question.options : [];
  return options.length > 0 ? options : [d.recommended ?? d.action];
};

const DAY_MS = 86_400_000;
const isoIn = (days: number) => {
  const d = new Date(Date.now() + days * DAY_MS);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};
/** The dates the person picks in one tap, and taking the date away. */
const DUE: { id: string; label: Key; days: number | null }[] = [
  { id: "today", label: "wk.due_today", days: 0 },
  { id: "tomorrow", label: "wk.due_tomorrow", days: 1 },
  { id: "week", label: "wk.due_week", days: 7 },
  { id: "month", label: "wk.due_month", days: 30 },
  { id: "none", label: "wk.due_none", days: null },
];

/** A value of the panel that opens a short list of choices, in the style of the app. */
function Choice(props: {
  label: string;
  value: JSX.Element;
  options: { id: string; label: string }[];
  current?: string;
  pick: (id: string) => void;
}) {
  const [open, setOpen] = createSignal(false);
  let root: HTMLDivElement | undefined;
  const onDown = (e: MouseEvent) => {
    if (!root?.contains(e.target as Node)) setOpen(false);
  };
  onMount(() => document.addEventListener("mousedown", onDown));
  onCleanup(() => document.removeEventListener("mousedown", onDown));
  return (
    <div
      class="wk-choice"
      ref={root}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open()) return;
        e.preventDefault();
        setOpen(false);
      }}
    >
      <button
        type="button"
        class="wk-choice-b"
        aria-haspopup="listbox"
        aria-expanded={open()}
        aria-label={props.label}
        onClick={() => setOpen((o) => !o)}
      >
        {props.value}
        <Icon name="down" />
      </button>
      <Show when={open()}>
        <div class="wk-choice-m" role="listbox" aria-label={props.label}>
          <For each={props.options}>
            {(o) => (
              <button
                type="button"
                role="option"
                aria-selected={o.id === props.current}
                onClick={() => {
                  setOpen(false);
                  props.pick(o.id);
                }}
              >
                <span>{o.label}</span>
                <Show when={o.id === props.current}>
                  <Icon name="check" />
                </Show>
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

/** The rarer gestures of the panel, behind « ⋯ »: open the session, rename, give a date, delete (confirmed inline). */
/** The sheet of `item` as the first message of a conversation: goal, done when, criteria, and the id to cite. */
export function brief(item: BacklogItem): string {
  const lines = [`Ticket ${item.id} : ${plainText(item.title)}`];
  if (item.sheet.goal) lines.push(`Objectif : ${item.sheet.goal}`);
  if (item.sheet.verify) lines.push(`Fini quand : ${item.sheet.verify}`);
  const proved = item.criteria.filter((c) => c.proof !== null).length;
  if (item.criteria.length > 0) {
    lines.push(`Critères (${proved}/${item.criteria.length}) :`);
    for (const c of item.criteria) lines.push(`- [${c.proof === null ? " " : "x"}] ${c.text}`);
  }
  lines.push(`Cite ${item.id} dans chaque commit pour que la livraison s'inscrive sur le ticket.`);
  return lines.join("\n");
}

function ItemMenu(props: {
  session?: string;
  dated: boolean;
  rename: () => void;
  date: () => void;
  remove: () => void;
}) {
  const [open, setOpen] = createSignal(false);
  const [confirming, setConfirming] = createSignal(false);
  let root: HTMLDivElement | undefined;
  const shut = () => {
    setOpen(false);
    setConfirming(false);
  };
  const onDown = (e: MouseEvent) => {
    if (!root?.contains(e.target as Node)) shut();
  };
  onMount(() => document.addEventListener("mousedown", onDown));
  onCleanup(() => document.removeEventListener("mousedown", onDown));
  const run = (f: () => void) => () => {
    shut();
    f();
  };
  return (
    <div
      class="wk-choice ip-menu"
      ref={root}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open()) return;
        e.preventDefault();
        shut();
      }}
    >
      <button
        type="button"
        class="btn ghost icon"
        aria-haspopup="menu"
        aria-expanded={open()}
        title={t("ip.more")}
        aria-label={t("ip.more")}
        onClick={() => (open() ? shut() : setOpen(true))}
      >
        <Icon name="more" />
      </button>
      <Show when={open()}>
        <div class="wk-choice-m" role="menu">
          <Show when={props.session}>
            {(id) => (
              <a role="menuitem" href={href(`/session?s=${id()}`)} onClick={shut}>
                {t("doing.open")}
              </a>
            )}
          </Show>
          <button type="button" role="menuitem" onClick={run(props.rename)}>
            {t("wk.rename")}
          </button>
          <Show when={!props.dated}>
            <button type="button" role="menuitem" onClick={run(props.date)}>
              {t("ip.set_date")}
            </button>
          </Show>
          <Show
            when={confirming()}
            fallback={
              <button type="button" role="menuitem" class="ip-danger" onClick={() => setConfirming(true)}>
                {t("ip.delete")}
              </button>
            }
          >
            <p class="ip-confirm">{t("ip.delete_q")}</p>
            <button type="button" role="menuitem" class="ip-danger" onClick={run(props.remove)}>
              {t("ip.delete_yes")}
            </button>
            <button type="button" role="menuitem" onClick={() => setConfirming(false)}>
              {t("tell.cancel")}
            </button>
          </Show>
        </div>
      </Show>
    </div>
  );
}

/** One item in the panel on the right, as an issue reads: its properties, what it is, its criteria, how it went. */
/**
 * The question an agent wrote in its last answer, with what follows it (its options): the last paragraph that asks.
 * `null` when the answer asks nothing in words.
 */
export function questionOf(d: SessionDetail): string | null {
  for (const turn of [...d.turns].reverse()) {
    const text = [...turn.blocks].reverse().find((b) => b.block === "text");
    if (text?.block !== "text") continue;
    const parts = text.text.trim().split(/\n\s*\n/);
    const at = parts.map((p) => p.includes("?")).lastIndexOf(true);
    return at < 0 ? null : parts.slice(at).join("\n\n");
  }
  return null;
}

/** A question an agent asked only in the text of its session: read here and answered here, the session one click
 * away. Before the session is read, or when its answer asks nothing in words, the link alone. */
function AskedInSession(props: {
  session: string;
  n: number | null;
  project: string;
  titles: ReadonlyMap<string, string>;
}) {
  const [detail] = createResource(
    () => props.session,
    async (id): Promise<SessionDetail | null> => {
      const res = await http(`/api/session?id=${encodeURIComponent(id)}`, undefined, {
        background: true,
        expect: [404],
      }).catch(() => null);
      return res?.ok ? ((await res.json()) as SessionDetail) : null;
    },
  );
  const question = () => {
    const d = detail();
    return d ? questionOf(d) : null;
  };
  const [reply, setReply] = createSignal("");
  const [sent, setSent] = createSignal(false);
  const answer = async (e: SubmitEvent) => {
    e.preventDefault();
    const text = reply().trim();
    if (!text) return;
    if (await send({ cmd: "session", session: props.session, command: { type: "prompt", text } })) {
      setSent(true);
      toast(t("wi.asked_sent"));
    }
  };
  const page = () => href(`/session?s=${props.session}`, props.project);
  return (
    <section class="wi-decision" aria-label={t("wi.decision")}>
      <h3>{props.n === null ? t("wi.asked_last") : t("wi.asked_step", { n: props.n })}</h3>
      <Show
        when={question()}
        fallback={
          <>
            <p class="muted">{t("wi.asked_why")}</p>
            <div class="wi-acts">
              <a class="btn primary" href={page()}>
                {t("wi.asked_go")}
              </a>
            </div>
          </>
        }
      >
        {(q) => (
          <>
            <Markdown text={readable(q(), [], props.titles)} class="wi-asked" />
            <Show when={!sent()} fallback={<p class="muted">{t("wi.asked_done")}</p>}>
              <form class="wi-answer" onSubmit={(e) => void answer(e)}>
                <textarea
                  class="input"
                  name="answer"
                  rows="2"
                  aria-label={t("wi.asked_answer")}
                  placeholder={t("wi.asked_answer")}
                  value={reply()}
                  onInput={(e) => setReply(e.currentTarget.value)}
                />
                <div class="wi-acts">
                  <button class="btn primary" type="submit" disabled={!reply().trim()}>
                    {t("wi.asked_send")}
                  </button>
                  <a class="btn ghost" href={page()}>
                    {t("wi.asked_open")}
                  </a>
                </div>
              </form>
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}

export default function Item(props: {
  item: BacklogItem;
  items: BacklogItem[];
  milestone?: BacklogMilestone;
  close: () => void;
  changed: () => void;
}) {
  const item = () => props.item;
  /** The titles of the items of its project: an agent's id alone reads as the title. */
  const titles = createMemo(
    () =>
      new Map(props.items.filter((i) => i.project === item().project).map((i) => [i.id, plainText(i.title)])),
  );
  /** The one state it shows, in its badge, its circle and its State field: « doing » once its work began. */
  const status = () => liveStatus(item(), props.items, agents().length > 0);
  const group = () =>
    GROUPS.find((g) => g.id === groupOf({ ...item(), status: status() })) as (typeof GROUPS)[number];
  const due = () => dueOf(item(), props.milestone);
  const sessions = createMemo(() =>
    state.sessions
      .filter((x) => x.project === item().project && itemOfTicket(x.ticket) === item().id)
      .sort((a, b) => b.started_at - a.started_at),
  );
  /** Its steps as the pilot planned them, each with its session's agent, its state and how long. */
  const timeline = () =>
    item().steps.map((s) => ({
      title: s.title,
      state: t(stepDropped(item(), s) ? "ip.ns_dropped" : (`ip.ns_${s.state}` as Key)),
      secs: s.started_at === null ? null : (s.ended_at ?? nowSecs()) - s.started_at,
    }));
  /** Its sessions at work, in the order of their steps. */
  const agents = () => {
    const rank = (s: Session) => s.step?.index ?? stepName(s.title)?.n ?? Number.MAX_SAFE_INTEGER;
    return workingOn(state.sessions, item().project, item().id).sort((a, b) => rank(a) - rank(b));
  };
  /** The branch of its work; the trunk says nothing. */
  const branch = () => {
    const b = sessions().find((s) => s.branch)?.branch ?? "";
    return b === "main" || b === "master" ? "" : b;
  };
  /** What waits for the person on this ticket: a framing question, a merge, a block, a budget. */
  const waits = () =>
    state.decisions.filter(
      (d) =>
        (d.project === item().project && itemOfTicket(d.ticket) === item().id) ||
        (d.session !== undefined && sessions().some((s) => s.id === d.session)),
    );
  const proved = () => item().criteria.filter((c) => c.proof !== null).length;
  const [comment, setComment] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  createEffect(
    on(
      () => item().id,
      () => {
        setBusy(false);
        setReworking(false);
        setReworkWhy("");
        setDating(false);
        setAllCriteria(false);
      },
      { defer: true },
    ),
  );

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
  const label = (s: BacklogStatus) =>
    t(
      SETTABLE.find((x) => x.id === s)?.label ??
        (s === "proposed" ? "wk.idea" : s === "framing" ? "kb.framing" : "kb.todo"),
    );
  const setStatus = (to: BacklogStatus) => {
    const was = item().status;
    if (to === was) return Promise.resolve();
    return edit(
      t("wi.moved", { title: plainText(item().title), to: label(to) }),
      () => send({ cmd: "backlog_set_status", id: item().id, status: to }),
      () => send({ cmd: "backlog_set_status", id: item().id, status: was }),
    );
  };
  /** Asks the pilot for this item now: it stays to do until its session starts, a refusal says why. */
  const start = async () => {
    if (!(await send({ cmd: "backlog_start", id: item().id }))) return;
    props.changed();
    toast(t("wi.starting", { title: plainText(item().title) }));
  };
  /** Opens a conversation on this item, its sheet as the first message (ADR 0023, Autopilot off). */
  const converse = () =>
    navigate(`/new?q=${encodeURIComponent(brief(item()))}`, {
      project: item().project,
    });
  const rename = async () => {
    const was = item().title;
    const next = (await prompt(t("wk.rename"), { value: was }))?.trim();
    if (!next || next === was) return;
    void edit(
      t("tell.saved"),
      () => send({ cmd: "backlog_rename", id: item().id, title: next }),
      () => send({ cmd: "backlog_rename", id: item().id, title: was }),
    );
  };
  const setDue = (choice: string) => {
    const days = DUE.find((d) => d.id === choice)?.days;
    const day = days === null || days === undefined ? "" : isoIn(days);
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
  const leaveBatch = () => {
    const apply = (solo: boolean) =>
      send({
        cmd: "backlog_set_fields",
        project: item().project,
        id: item().id,
        set: solo ? { batch: "solo" } : {},
        unset: solo ? [] : ["batch"],
      });
    void edit(
      t("tell.saved"),
      () => apply(true),
      () => apply(false),
    );
  };
  const remove = () =>
    edit(
      t("tell.removed", { what: plainText(item().title) }),
      () => send({ cmd: "backlog_remove", id: item().id }),
      () =>
        send({
          cmd: "backlog_restore",
          project: item().project,
          id: item().id,
        }),
    ).then(props.close);
  const relaunch = async () => {
    setBusy(true);
    const moved =
      (await send({
        cmd: "backlog_set_status",
        id: item().id,
        status: "todo",
      })) && (await send({ cmd: "pilot_next", project: item().project }));
    setBusy(false);
    props.changed();
    if (moved) toast(t("wi.relaunched"));
  };
  const undoDelivery = async () => {
    if (await send({ cmd: "backlog_undo", id: item().id })) toast(t("kb.undone"));
    props.changed();
  };

  /** The proofs of every criterion hold. */
  const green = () => item().criteria.length > 0 && proved() === item().criteria.length;
  /** A merge of one of its steps still waits for the person. */
  const merging = () => waits().some((d) => mergeOf(d) ?? legacyMergeOf(d));
  /** Its steps merged so far. */
  const merged = () => item().steps.filter((s) => s.state === "done").length;
  /** The review sheet: to review, no merge asked through the inbox; it says what is merged and proved. */
  const validates = () => group().id === "review" && waits().length === 0;
  /** Every step merged and every proof green: the delivery reads as complete. */
  const complete = () => merged() === item().steps.length && (item().criteria.length === 0 || green());
  /** The decisions the agents took for the person, with what they chose. */
  const decided = () => (item().sheet?.decisions ?? []).filter((d) => d.answer !== null);
  /**
   * A question no card of the inbox carries: a step that waits for an answer in its session, or the last session of a
   * step that stopped its turn, the question written in its answer. The sheet sends to it rather than hide it.
   */
  const asked = () => {
    if (item().status === "done") return [];
    const carried = (id: string) => waits().some((d) => d.session === id);
    const steps = item()
      .steps.map((s, i) => ({ s, n: i + 1 }))
      .filter(({ s }) => s.state === "waiting_decision" && s.session && !carried(s.session))
      .map(({ s, n }) => ({ session: s.session as string, n: n as number | null }));
    const last = sessions()[0];
    // Only the session of a step not done: a conversation the person opened is idle after each of its answers.
    const stopped =
      last &&
      last.state === "idle" &&
      agents().length === 0 &&
      item().steps.some((x) => x.session === last.id && x.state !== "done") &&
      !carried(last.id) &&
      !steps.some((x) => x.session === last.id)
        ? [{ session: last.id, n: null }]
        : [];
    return [...steps, ...stopped];
  };
  /** Something waits for the person on this ticket: the block « À toi » shows. */
  const turn = () =>
    waits().length > 0 ||
    asked().length > 0 ||
    group().id === "ideas" ||
    validates() ||
    item().status === "blocked";
  /** What the badge says: the state, the step, and what it waits for — never more than the data says. */
  const badge = () => {
    const parts = [t(group().label)];
    const c = stepCount(item());
    if (c) parts.push(t("wk.steps", { n: c.done, of: c.of }));
    if (c?.dropped) parts.push(t("ip.dropped", { n: c.dropped }));
    if (merging()) parts.push(t("ip.waits_merge"));
    else if (validates()) parts.push(t("ip.waits_validation"));
    else if (waits().length > 0) parts.push(t("ip.waits_answer"));
    else if (agents().length > 0) parts.push(t("ip.agent_works"));
    return parts.join(" · ");
  };
  /** How far it is, in percent: delivered, the steps merged, the daemon's weighed criteria, else the criteria proved; `null` without a measure. */
  const progress = (): number | null => {
    if (item().status === "done") return 100;
    const c = stepCount(item());
    if (c) return (c.done / c.of) * 100;
    const weighed = item().progress;
    if (weighed !== undefined) return weighed;
    const total = item().criteria.length;
    return total > 0 ? (proved() / total) * 100 : null;
  };
  const [dating, setDating] = createSignal(false);
  const [allCriteria, setAllCriteria] = createSignal(false);
  /** The work began: a criterion without proof is under way, not untouched. */
  const started = () => ["doing", "test", "blocked"].includes(item().status) || sessions().length > 0;
  const [reworking, setReworking] = createSignal(false);
  const [reworkWhy, setReworkWhy] = createSignal("");
  /** Not quite: the item goes back to work and the agent gets the reason. */
  const rework = async () => {
    const why = reworkWhy().trim();
    await setStatus("doing");
    setReworking(false);
    setReworkWhy("");
    const reply = await ask({
      cmd: "intent",
      text: `${item().title}: ${why}`,
      project: item().project,
      autonomous: null,
    });
    if (!reply) toast(t("wi.error"), { error: true });
  };
  /** One answer only: the buttons stay off until it is applied. */
  const act = async (run: () => Promise<unknown>) => {
    if (busy()) return;
    setBusy(true);
    await run();
    setBusy(false);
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

  return (
    <Panel
      open
      onClose={props.close}
      title={<Rich text={item().title} />}
      status={<StatusIcon item={{ ...item(), status: status() }} />}
      menu={
        <ItemMenu
          session={sessions()[0]?.id}
          dated={!!due()}
          rename={() => void rename()}
          date={() => setDating(true)}
          remove={() => void remove()}
        />
      }
    >
      <Show when={turn()}>
        <section class="wi-turn" aria-label={t("ip.turn")}>
          <h3 class="wi-turn-h">{t("ip.turn")}</h3>
          <For each={waits()}>
            {(d) => (
              <Show
                when={mergeOf(d) ?? legacyMergeOf(d)}
                keyed
                fallback={
                  <section class="wi-decision" aria-label={t("wi.decision")}>
                    <h3>{sayText(d.title)}</h3>
                    <Show when={d.why}>{(why) => <p>{sayText(why())}</p>}</Show>
                    <div class="wi-acts">
                      <For each={choicesOf(d)}>
                        {(choice, i) => (
                          <button
                            class={i() === 0 ? "btn primary" : "btn"}
                            type="button"
                            disabled={busy()}
                            onClick={() => {
                              setBusy(true);
                              resolve([d], i() === 0 ? null : choice);
                            }}
                          >
                            {sayText(choice)}
                          </button>
                        )}
                      </For>
                    </div>
                  </section>
                }
              >
                {(m) => <MergeAsk d={d} m={m} what={plainText(item().title)} green={green()} />}
              </Show>
            )}
          </For>
          <For each={asked()}>
            {(a) => <AskedInSession {...a} project={item().project} titles={titles()} />}
          </For>
          <Show when={group().id === "ideas"}>
            <section class="wi-decision" aria-label={t("wi.decision")}>
              <h3>{t("wi.idea_q")}</h3>
              <div class="wi-acts">
                <button
                  class="btn primary"
                  type="button"
                  disabled={busy()}
                  onClick={() => void act(() => setStatus("todo"))}
                >
                  {t("wi.idea_yes")}
                </button>
                <button class="btn" type="button" disabled={busy()} onClick={() => void act(remove)}>
                  {t("wi.idea_no")}
                </button>
              </div>
            </section>
          </Show>
          <Show when={validates()}>
            <section class="wi-decision" aria-label={t("wi.decision")}>
              <h3>{t("ip.validate_q")}</h3>
              <p class="muted">
                {complete()
                  ? t(item().criteria.length > 0 ? "ip.validate_why" : "ip.validate_why_none")
                  : t("ip.validate_partial", { n: merged(), of: item().steps.length })}
              </p>
              <Show when={item().sheet?.review && item().sheet?.review_reason}>
                {(why) => <p>{t("ip.review_asked", { why: why() })}</p>}
              </Show>
              <Show when={item().criteria.length > 0}>
                <p>
                  {green() ? "✓ " : ""}
                  {t("ip.proofs", { n: proved(), of: item().criteria.length })}
                </p>
              </Show>
              <Show when={decided().length > 0}>
                <p class="muted">{t("ip.decided")}</p>
                <ul class="wi-decided">
                  <For each={decided()}>
                    {(d) => (
                      <li>
                        {sayText(d.question)} → <b>{sayText(d.answer ?? "")}</b>
                      </li>
                    )}
                  </For>
                </ul>
              </Show>
              <Show when={reworking()}>
                <input
                  class="note"
                  type="text"
                  value={reworkWhy()}
                  placeholder={t("ip.rework_ph")}
                  aria-label={t("ip.rework_ph")}
                  onInput={(e) => setReworkWhy(e.currentTarget.value)}
                />
              </Show>
              <div class="wi-acts">
                <Show
                  when={reworking()}
                  fallback={
                    <>
                      <button
                        class="btn primary"
                        type="button"
                        disabled={busy()}
                        onClick={() => void act(() => setStatus("done"))}
                      >
                        {t("ip.validate")}
                      </button>
                      <button class="btn" type="button" disabled={busy()} onClick={() => setReworking(true)}>
                        {t("ip.rework_open")}
                      </button>
                      <Show when={sessions()[0]}>
                        {(last) => (
                          <button
                            class="btn quiet"
                            type="button"
                            onClick={() =>
                              navigate(`/session?s=${last().id}&diff=1`, { project: item().project })
                            }
                          >
                            {t("ip.diff_full")}
                          </button>
                        )}
                      </Show>
                    </>
                  }
                >
                  <button
                    class="btn primary"
                    type="button"
                    disabled={busy() || reworkWhy().trim() === ""}
                    onClick={() => void act(rework)}
                  >
                    {t("ip.rework")}
                  </button>
                  <button class="btn" type="button" onClick={() => setReworking(false)}>
                    {t("tell.cancel")}
                  </button>
                </Show>
              </div>
            </section>
          </Show>
          <Show when={item().status === "blocked"}>
            <section class="wi-decision" aria-label={t("wl.blocked")}>
              <h3>
                {blockedWhy(item()) ? t("wi.blocked_why", { why: blockedWhy(item()) }) : t("wi.at_blocked")}
              </h3>
              <div class="wi-acts">
                <button class="btn primary" type="button" disabled={busy()} onClick={() => void relaunch()}>
                  {t("wi.relaunch")}
                </button>
                <Show when={sessions()[0]}>
                  {(last) => (
                    <a class="btn" href={href(`/session?s=${last().id}`)}>
                      {t("wi.last_session")}
                    </a>
                  )}
                </Show>
              </div>
            </section>
          </Show>
        </section>
      </Show>

      <div class="ip-head">
        <span class={`sbadge ${TONE[group().id]}`}>{badge()}</span>
        <Show when={progress()}>{(p) => <Progress pct={p()} status="run" label={t("ip.progress")} />}</Show>
        <dl class="wk-props">
          <dt>{t("wk.state")}</dt>
          <dd>
            <Choice
              label={t("wk.state")}
              value={label(status())}
              options={SETTABLE.map((s) => ({ id: s.id, label: t(s.label) }))}
              current={status()}
              pick={(id) => void setStatus(id as BacklogStatus)}
            />
          </dd>
          <dt>{t("wk.project")}</dt>
          <dd>
            <ProjectTag id={item().project} />
          </dd>
          <Show when={props.milestone}>
            {(m) => (
              <>
                <dt>{t("wi.milestone")}</dt>
                <dd>
                  <span class="wk-clip">
                    {m().title}
                    {m().due ? ` · ${dayLabel(m().due as string)}` : ""}
                  </span>
                </dd>
              </>
            )}
          </Show>
          <dt>{t("wi.expected")}</dt>
          <dd>
            <Choice
              label={t("wi.expected")}
              value={due() ? dayLabel(due() as string) : t("wk.no_due")}
              options={DUE.filter((d) => d.days !== null || item().fields.due).map((d) => ({
                id: d.id,
                label: t(d.label),
              }))}
              pick={setDue}
            />
            <Show when={due() && !item().fields.due}>
              <span class="muted">{t("wi.from_milestone", { date: dayLabel(due() as string) })}</span>
            </Show>
          </dd>
          <Show when={item().batch.length > 0}>
            <dt>{t("wi.batch")}</dt>
            <dd>
              {item().batch.join(", ")}{" "}
              <button type="button" class="btn" onClick={leaveBatch}>
                {t("wi.leave_batch")}
              </button>
            </dd>
          </Show>
          <Show when={agents().length > 0}>
            <dt>{t("wk.agent")}</dt>
            <dd class="wk-agents">
              <For each={agents()}>{(a) => <AgentLine s={a} />}</For>
            </dd>
          </Show>
          <dt>{t("wi.who")}</dt>
          <dd>{item().assignee === "agent" ? t("wl.agent") : t("wl.you")}</dd>
          <Show when={branch()}>
            <dt>{t("wk.branch")}</dt>
            <dd class="mono">
              <Icon name="branch" />
              <span class="wk-clip">{branch()}</span>
            </dd>
          </Show>
        </dl>
        {/* Why it was closed; a reason that already says « Clos le … » is shown as written. */}
        <Show when={item().status === "done" && item().fields.decision?.trim()}>
          {(why) => <p class="muted">{/^clos/i.test(why()) ? why() : t("ip.closed_why", { why: why() })}</p>}
        </Show>
        <Show when={item().status === "todo" && blockedWhy(item())}>
          {(why) => <p class="muted">{t("wi.stopped_why", { why: why() })}</p>}
        </Show>
        <For each={item().sheet.decisions.filter((d) => d.answer === null && d.due_at !== null)}>
          {(d) => (
            <p class="muted">
              {t("wi.silence", {
                q: d.question,
                r: d.recommended ?? "",
                at: clock(d.due_at ?? 0),
              })}
            </p>
          )}
        </For>
      </div>

      <Show when={item().body}>{(text) => <Markdown text={text()} class="wk-desc" />}</Show>
      <Show when={item().proof?.summary}>
        {(text) => <Markdown text={readable(text(), [], titles())} class="wk-desc" />}
      </Show>

      <Show when={item().sheet.assumptions.length > 0}>
        <section class="wk-sect">
          <h3>{t("wk.assumptions")}</h3>
          <ul class="wk-crit">
            <For each={item().sheet.assumptions}>{(a) => <li>{sayText(a)}</li>}</For>
          </ul>
        </section>
      </Show>

      <Show when={item().criteria.length > 0}>
        <section class="wk-sect">
          <h3>{t("wk.criteria", { n: proved(), total: item().criteria.length })}</h3>
          <ul class="wk-crit">
            <For each={allCriteria() ? item().criteria : item().criteria.slice(0, CRITERIA)}>
              {(c) => (
                <li classList={{ ok: c.proof !== null }}>
                  <Show when={c.proof !== null} fallback={<i class="wk-st" aria-hidden="true" />}>
                    <Icon name="check" />
                  </Show>
                  <span>
                    <Rich text={c.text} />
                    <Show
                      when={c.proof}
                      fallback={
                        <small class="muted">{t(started() ? "ip.crit_doing" : "ip.crit_todo")}</small>
                      }
                    >
                      {(p) => (
                        <small class="muted">
                          {t("ip.crit_proved")}
                          {" · "}
                          <Show when={/^https?:\/\//.test(p())} fallback={<span class="mono">{p()}</span>}>
                            <a href={p()} target="_blank" rel="noreferrer">
                              {t("ip.crit_proof")}
                            </a>
                          </Show>
                        </small>
                      )}
                    </Show>
                  </span>
                </li>
              )}
            </For>
          </ul>
          <Show when={item().criteria.length > CRITERIA}>
            <button class="btn sm ghost" type="button" onClick={() => setAllCriteria((o) => !o)}>
              {allCriteria() ? t("wk.fewer") : t("ip.crit_more", { n: item().criteria.length - CRITERIA })}
            </button>
          </Show>
        </section>
      </Show>

      <Show when={item().proof}>
        {(proof) => (
          <Show
            when={proof().shots.length > 0}
            fallback={
              <Show when={proof().no_capture}>
                <p class="muted">{t("kb.no_capture")}</p>
              </Show>
            }
          >
            <div class="kb-shots">
              <For each={SHOT_IDS.filter((id) => proof().shots.includes(id))}>
                {(id) => (
                  <figure>
                    <img
                      loading="lazy"
                      alt={t(SHOT_LABELS[id])}
                      src={`/api/backlog/proof?p=${encodeURIComponent(item().project)}&id=${encodeURIComponent(item().id)}&shot=${id}`}
                    />
                    <figcaption class="muted">{t(SHOT_LABELS[id])}</figcaption>
                  </figure>
                )}
              </For>
            </div>
          </Show>
        )}
      </Show>

      <Show when={timeline().length > 0}>
        <section class="wk-sect">
          <h3>{t("wk.run")}</h3>
          <ol class="wk-steps">
            <For each={timeline()}>
              {(s, i) => (
                <li>
                  <span class="wk-clip">
                    {t("ip.step_n", { n: i() + 1 })} · {stepTitle(s.title) || t("ip.step_untitled")}
                  </span>
                  <span class="muted">
                    {[s.state, s.secs === null ? "" : duration(s.secs)].filter(Boolean).join(" · ")}
                  </span>
                </li>
              )}
            </For>
          </ol>
        </section>
      </Show>

      <div class="wk-acts">
        <Show when={status() === "todo" || status() === "proposed"}>
          <button class="btn sm primary" type="button" onClick={() => void start()}>
            {t("wi.start")}
          </button>
          <button class="btn sm" type="button" onClick={converse}>
            {t("wi.converse")}
          </button>
        </Show>
        <For each={item().links.filter((l) => l.kind === "preview")}>
          {(l) => (
            <a class="btn sm" href={l.url} target="_blank" rel="noreferrer">
              {t("kb.preview")}
            </a>
          )}
        </For>
        <Show when={item().status === "done" && item().links.some((l) => l.kind === "pr")}>
          <button class="btn sm" type="button" onClick={() => void undoDelivery()}>
            {t("kb.undo_delivery")}
          </button>
        </Show>
      </div>

      <form class="wk-comment" onSubmit={(e) => void say(e)}>
        <input
          class="input"
          type="text"
          name="comment"
          aria-label={t("wi.comment")}
          placeholder={t("wi.comment")}
          value={comment()}
          onInput={(e) => setComment(e.currentTarget.value)}
        />
      </form>
    </Panel>
  );
}

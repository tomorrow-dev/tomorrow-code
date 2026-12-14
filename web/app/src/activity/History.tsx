import { createSignal, For, Show } from "solid-js";
import { useNow } from "../doing/Agent";
import { useItems } from "../doing/items";
import { itemOfTicket } from "../doing/rules";
import { fullDate, when } from "../format";
import type { BacklogItem } from "../gen/BacklogItem";
import type { DecidedForYou } from "../gen/DecidedForYou";
import type { Decision } from "../gen/Decision";
import { say, t } from "../i18n";
import { plainText } from "../pages/session/md";
import { Rich } from "../pages/session/Rich";
import { navigate } from "../router";
import { Icon } from "../shell/Icon";
import { toast } from "../ui";
import { type Act, ActionMenu, useActionMenu } from "../ui/ActionMenu";
import { defineActions } from "../ui/actions";
import { Empty } from "../ui/Empty";
import { Panel } from "../ui/Panel";
import { chosenText, decidedShown, notices, stopped } from "./Activity";
import "./history.css";
import { activityOpen, closeActivity, undoDecided } from "./store";

/** The decided lines a ticket shows before « N more ». */
const FOLDED_AFTER = 3;

/** A notice in words: one human sentence, the technical detail apart (folded), and what fixes it when there is one. */
interface Told {
  d: Decision;
  text: string;
  detail: string | null;
  help?: { label: string; href: string };
}

/** Where each tool the workspaces prepare with is installed from. */
const INSTALL: Record<string, string> = {
  pnpm: "https://pnpm.io/installation",
  npm: "https://nodejs.org/en/download",
  mise: "https://mise.jdx.dev/getting-started.html",
};

/**
 * « daemon.task_failed<US>id<US>error », the stops of the pilot the daemon writes in English and other raw phrases
 * become a sentence a person reads, the error folded; an item is named by its title, never by its file. `titleOf`
 * finds the title of an item from its handle (`ol55-direction-artistique`).
 */
function tell(d: Decision, titleOf: (handle: string) => string): Told {
  const raw = (d.detail.kind === "notice" ? d.detail.text : d.title).trim();
  const [key, , error] = raw.split("\u001f");
  if (key === "daemon.task_failed") return { d, text: t("act.task_failed"), detail: error ?? null };
  const noCode = /^(?:pilot paused: )?item (\S+) is done with no code on main\b/.exec(raw);
  if (noCode) return { d, text: t("act.no_code", { what: titleOf(noCode[1] ?? "") }), detail: null };
  const failing = /^pilot stopped: "(.+)" keeps failing$/.exec(raw);
  if (failing) return { d, text: t("act.pilot_failing", { what: failing[1] ?? "" }), detail: null };
  if (raw === "pilot stopped: a question waits for you")
    return { d, text: t("act.pilot_question"), detail: null };
  if (raw === "pilot stopped: an irreversible action waits for your decision")
    return { d, text: t("act.pilot_irreversible"), detail: null };
  const stopped = /^pilot stopped: (.+)$/.exec(raw);
  if (stopped) return { d, text: t("act.pilot_stopped"), detail: stopped[1] ?? null };
  const backlog = /^backlog update: (.+)$/.exec(raw);
  if (backlog) return { d, text: t("act.backlog_unsaved"), detail: backlog[1] ?? null };
  const missing = /^outils manquants : (.+)$/.exec(raw);
  if (missing) {
    const tools = (missing[1] ?? "").split(", ");
    const first = tools.find((tool) => INSTALL[tool]);
    return {
      d,
      text: t("act.tools_missing", { what: tools.join(", "), n: tools.length }),
      detail: t("act.tools_missing_why"),
      help: first
        ? { label: t("act.tools_install", { what: first }), href: INSTALL[first] ?? "" }
        : undefined,
    };
  }
  const text = say(raw);
  const cut = cutOf(text);
  return cut > 0 && text.length > 90
    ? { d, text: text.slice(0, cut), detail: text.slice(cut + 2) }
    : { d, text, detail: null };
}

/** Where a long notice splits into its sentence and its detail: the first « : » outside a quoted title, which stays
 * whole (« DA : hiérarchie de l'écran »); -1 when there is none. */
function cutOf(text: string): number {
  let depth = 0;
  for (let i = 0; i < text.length - 1; i++) {
    const c = text[i];
    if (c === "«" || c === "“") depth++;
    else if ((c === "»" || c === "”") && depth > 0) depth--;
    else if (c === ":" && text[i + 1] === " " && depth === 0) return i;
  }
  return -1;
}

const copy = (text: string) => void navigator.clipboard?.writeText(text).then(() => toast(t("act.copied")));

/** The actions of a notification (ADR 0024): change what was decided for you, open the session it comes from, copy
 * it. */
const noticeActs = defineActions(
  "notification",
  (n: { text: string; session?: string | null; decided?: DecidedForYou }): Act[] => {
    const out: Act[] = [];
    const d = n.decided;
    if (d && !d.by_you)
      out.push({ id: "change", label: t("act.change"), icon: "undo", run: () => void undoDecided(d) });
    const s = n.session;
    if (s)
      out.push({
        id: "session",
        label: t("act.open_session"),
        icon: "chat",
        run: () => {
          closeActivity();
          navigate(`/session?s=${s}`);
        },
      });
    out.push({ id: "copy", label: t("act.copy"), icon: "clip", run: () => copy(n.text) });
    return out;
  },
);
type NoticeOf = Parameters<typeof noticeActs>[0];

function Decided(props: { d: DecidedForYou; now: number }) {
  const menu = useActionMenu<NoticeOf>(noticeActs);
  const of = (): NoticeOf => ({
    text: props.d.chosen ? `${say(props.d.title)} : ${chosenText(props.d.chosen)}` : say(props.d.title),
    decided: props.d,
  });
  return (
    <li class="act-line" data-state="decided" {...menu.on(of())}>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={noticeActs(m().of)} close={menu.close} />}
      </Show>
      <span class="act-ico">
        <Icon name={props.d.by_you ? "check" : "wand"} />
      </span>
      <span class="act-txt">
        <span class="act-label">
          {props.d.chosen ? (
            t(props.d.by_you ? "act.you_chose" : "act.chose", { what: chosenText(props.d.chosen) })
          ) : (
            <Rich text={say(props.d.title)} />
          )}
        </span>
        <span class="act-state">
          <Show when={props.d.chosen}>
            <Rich text={say(props.d.title)} />
            {" · "}
          </Show>
          <span class="act-when" title={fullDate(props.d.at)}>
            {when(props.d.at, props.now)}
          </span>
        </span>
      </span>
      <Show when={!props.d.by_you}>
        <span class="act-btns">
          <button
            type="button"
            class="act-btn"
            title={t(props.d.inverse ? "act.undo_effect" : "act.undo_asks_hint")}
            onClick={() => void undoDecided(props.d)}
          >
            {t("act.change")}
          </button>
        </span>
      </Show>
    </li>
  );
}

function Notice(props: { n: Told; now: number }) {
  const menu = useActionMenu<NoticeOf>(noticeActs);
  const of = (): NoticeOf => ({ text: props.n.text, session: props.n.d.session });
  return (
    <li class="act-line" data-state="notice" {...menu.on(of())}>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={noticeActs(m().of)} close={menu.close} />}
      </Show>
      <span class="act-ico">
        <Icon name="bell" />
      </span>
      <span class="act-txt">
        <span class="act-label">
          <Rich text={props.n.text} />
        </span>
        <Show when={props.n.detail}>
          {(detail) => (
            <details class="act-detail">
              <summary>{t("act.detail")}</summary>
              <span class="mono">{detail()}</span>
            </details>
          )}
        </Show>
        <span class="act-state" title={fullDate(props.n.d.created_at)}>
          {when(props.n.d.created_at, props.now)}
        </span>
      </span>
      <Show when={props.n.help}>
        {(help) => (
          <span class="act-btns">
            <a class="act-btn" href={help().href} target="_blank" rel="noopener noreferrer">
              {help().label}
            </a>
          </span>
        )}
      </Show>
    </li>
  );
}

/** An item stopped for the person: what stopped it in words, the reason of the daemon folded, « Voir » opens it. */
function Stopped(props: { i: BacklogItem; now: number }) {
  const why = () => props.i.fields.blocked?.trim() ?? "";
  const open = () => {
    closeActivity();
    navigate(`/work?item=${encodeURIComponent(props.i.id)}`, { project: props.i.project });
  };
  return (
    <li class="act-line" data-state="notice">
      <span class="act-ico">
        <Icon name="alert" />
      </span>
      <span class="act-txt">
        <span class="act-label">{t("act.stopped", { what: plainText(props.i.title) })}</span>
        <Show when={why()}>
          {(w) =>
            /the merge was reverted/.test(w()) ? (
              <>
                <span class="act-state">{t("act.merge_reverted")}</span>
                <details class="act-detail">
                  <summary>{t("act.detail")}</summary>
                  <span class="mono">{w()}</span>
                </details>
              </>
            ) : (
              <span class="act-state">{w()}</span>
            )
          }
        </Show>
        <span class="act-state" title={fullDate(props.i.updated_at)}>
          {when(props.i.updated_at, props.now)}
        </span>
      </span>
      <span class="act-btns">
        <button type="button" class="act-btn" onClick={open}>
          {t("act.see")}
        </button>
      </span>
    </li>
  );
}

interface Group {
  title: string;
  at: number;
  decided: DecidedForYou[];
  told: Told[];
}

function TicketGroup(props: { g: Group; now: number }) {
  const [all, setAll] = createSignal(false);
  const shown = () => (all() ? props.g.decided : props.g.decided.slice(0, FOLDED_AFTER));
  return (
    <section class="act-group">
      <h3 class="act-h">{props.g.title}</h3>
      <ul class="act-list">
        <For each={shown()}>{(d) => <Decided d={d} now={props.now} />}</For>
        <For each={props.g.told}>{(n) => <Notice n={n} now={props.now} />}</For>
      </ul>
      <Show when={!all() && props.g.decided.length > FOLDED_AFTER}>
        <button type="button" class="act-btn quiet" onClick={() => setAll(true)}>
          {t("act.more", { n: props.g.decided.length - FOLDED_AFTER })}
        </button>
      </Show>
    </section>
  );
}

/**
 * What happened without you (spec 5 § 5 ter), newest first, grouped by ticket: what was decided for you, with
 * « Changer », and the informations of the daemon in words, the duplicates merged.
 */
export default function History() {
  const now = useNow();
  const items = useItems();
  const titleOf = (d: Decision): string => {
    const id = itemOfTicket(d.ticket);
    return items().find((i) => i.id === id && i.project === d.project)?.title ?? t("act.other");
  };
  /** The title of the item of a handle (`ol55-direction-artistique`), the handle itself when it is not loaded. */
  const titleOfHandle =
    (d: Decision) =>
    (handle: string): string => {
      const item = items().find(
        (i) => i.project === d.project && (handle === i.id || handle.startsWith(`${i.id}-`)),
      );
      return item ? plainText(item.title) : handle;
    };
  const groups = (): Group[] => {
    const by = new Map<string, Group>();
    const group = (title: string, at: number): Group => {
      const g = by.get(title) ?? { title, at, decided: [], told: [] };
      g.at = Math.max(g.at, at);
      by.set(title, g);
      return g;
    };
    for (const d of decidedShown()) group(d.ticket ?? t("act.other"), d.at).decided.push(d);
    const seen = new Set<string>();
    for (const d of [...notices()].sort((a, b) => b.created_at - a.created_at)) {
      const n = tell(d, titleOfHandle(d));
      const title = titleOf(d);
      const key = `${title}\u001f${n.text}`;
      if (seen.has(key)) continue;
      seen.add(key);
      group(title, d.created_at).told.push(n);
    }
    return [...by.values()].sort((a, b) => b.at - a.at);
  };
  return (
    <Panel open={activityOpen()} onClose={closeActivity} title={t("act.title")}>
      <Show when={stopped().length > 0}>
        <section class="act-group">
          <h3 class="act-h">{t("act.yours")}</h3>
          <ul class="act-list">
            <For each={stopped()}>{(i) => <Stopped i={i} now={now()} />}</For>
          </ul>
        </section>
      </Show>
      <Show
        when={groups().length > 0}
        fallback={
          <Show when={stopped().length === 0}>
            <Empty icon="bell" text={t("act.none")} />
          </Show>
        }
      >
        <For each={groups()}>{(g) => <TicketGroup g={g} now={now()} />}</For>
      </Show>
    </Panel>
  );
}

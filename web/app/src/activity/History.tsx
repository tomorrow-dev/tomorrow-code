import { createSignal, For, Show } from "solid-js";
import { useNow } from "../doing/Agent";
import { useItems } from "../doing/items";
import { itemOfTicket } from "../doing/rules";
import { fullDate, when } from "../format";
import type { DecidedForYou } from "../gen/DecidedForYou";
import type { Decision } from "../gen/Decision";
import { say, t } from "../i18n";
import { Rich } from "../pages/session/Rich";
import { navigate } from "../router";
import { Icon } from "../shell/Icon";
import { toast } from "../ui";
import { type Act, ActionMenu, useActionMenu } from "../ui/ActionMenu";
import { defineActions } from "../ui/actions";
import { Empty } from "../ui/Empty";
import { Panel } from "../ui/Panel";
import { notices } from "./Activity";
import "./history.css";
import { activityOpen, closeActivity, decided, undoDecided } from "./store";

/** The decided lines a ticket shows before « N more ». */
const FOLDED_AFTER = 3;

/** A notice in words: one human sentence, and the technical detail apart (folded). */
interface Told {
  d: Decision;
  text: string;
  detail: string | null;
}

/** « daemon.task_failed<US>id<US>error » and other raw phrases become a sentence a person reads, the error folded. */
function tell(d: Decision): Told {
  const raw = d.detail.kind === "notice" ? d.detail.text : d.title;
  const [key, , error] = raw.split("\u001f");
  if (key === "daemon.task_failed") return { d, text: t("act.task_failed"), detail: error ?? null };
  const text = say(raw);
  const cut = text.indexOf(": ");
  return cut > 0 && text.length > 90
    ? { d, text: text.slice(0, cut), detail: text.slice(cut + 2) }
    : { d, text, detail: null };
}

const copy = (text: string) => void navigator.clipboard?.writeText(text).then(() => toast(t("act.copied")));

/** The actions of a notification (ADR 0024): change what was decided for you, open the session it comes from, copy
 * it. */
const noticeActs = defineActions(
  "notification",
  (n: { text: string; session?: string | null; decided?: DecidedForYou }): Act[] => {
    const out: Act[] = [];
    const d = n.decided;
    if (d) out.push({ id: "change", label: t("act.change"), icon: "undo", run: () => void undoDecided(d) });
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
    text: props.d.chosen ? `${say(props.d.title)} : ${say(props.d.chosen)}` : say(props.d.title),
    decided: props.d,
  });
  return (
    <li class="act-line" data-state="decided" {...menu.on(of())}>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={noticeActs(m().of)} close={menu.close} />}
      </Show>
      <span class="act-ico">
        <Icon name="wand" />
      </span>
      <span class="act-txt">
        <span class="act-label">
          {props.d.chosen ? (
            t("act.chose", { what: say(props.d.chosen) })
          ) : (
            <Rich text={say(props.d.title)} />
          )}
        </span>
        <span class="act-state">
          <Show when={props.d.chosen}>
            <Rich text={say(props.d.title)} />
            {" · "}
          </Show>
          <span title={fullDate(props.d.at)}>{when(props.d.at, props.now)}</span>
        </span>
      </span>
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
  const groups = (): Group[] => {
    const by = new Map<string, Group>();
    const group = (title: string, at: number): Group => {
      const g = by.get(title) ?? { title, at, decided: [], told: [] };
      g.at = Math.max(g.at, at);
      by.set(title, g);
      return g;
    };
    for (const d of decided()) group(d.ticket ?? t("act.other"), d.at).decided.push(d);
    const seen = new Set<string>();
    for (const d of [...notices()].sort((a, b) => b.created_at - a.created_at)) {
      const n = tell(d);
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
      <Show when={groups().length > 0} fallback={<Empty icon="bell" text={t("act.none")} />}>
        <For each={groups()}>{(g) => <TicketGroup g={g} now={now()} />}</For>
      </Show>
    </Panel>
  );
}

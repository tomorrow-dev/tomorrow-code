import { createContext, createSignal, For, type JSX, Show, useContext } from "solid-js";
import { act, acts, markOf, retry as retryAct } from "../../activity/store";
import { refusalQuiet } from "../../data";
import type { Setting } from "../../gen/Setting";
import type { SettingsDoc } from "../../gen/SettingsDoc";
import type { SettingText } from "../../gen/SettingText";
import type { SettingValue } from "../../gen/SettingValue";
import { type Key, locale, t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { href } from "../../router";
import { Icon } from "../../shell/Icon";
import { Select } from "../../ui/Select";
import "./fields.css";

const load = (scope: string): Promise<SettingsDoc> =>
  getJson(`/api/settings?scope=${encodeURIComponent(scope)}`);

/** Settings that change what is done without asking: a short question with the consequence comes first. */
const SENSITIVE = new Set(["level", "autonomy", "guardProfile", "default_permissions"]);
/** The values that ask for more care, never for a question. */
const CAREFUL = new Set(["validate_all", "cautious", "safe"]);
/** Read once at the start. */
const RESTART = new Set(["lang", "workers", "memory_reserve_mb", "disk_alert_mb", "subagents"]);

const num = (v: SettingValue): number | null => (v.t === "number" ? v.v : null);
const list = (v: SettingValue): string[] => (v.t === "list" ? v.v : []);
export const text = (v: SettingValue): string =>
  v.t === "text" ? v.v : v.t === "bool" ? String(v.v) : v.t === "number" ? String(v.v) : "";

const option = (o: string): string => {
  const key = `opt.${o}` as Key;
  const said = t(key);
  return said === key ? o : said;
};

/** What the setting says in the language of the person: the plain text of the daemon, else its label and
 * the first line of its hint. */
function words(s: Setting): SettingText {
  const own = locale() === "fr" ? s.fr : s.en;
  if (own) return own;
  return {
    title: s.label,
    plain: s.hint.split(/(?<=\.)\s/)[0] ?? "",
    detail: s.hint,
    placeholder: null,
    unit: null,
  };
}

/** Lower case and without accents, so « general » finds « Général ». */
export const fold = (s: string): string =>
  s
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

/** The search of the page, folded: a row that does not match hides itself. */
export const Query = createContext<() => string>(() => "");

/** One setting: its title and one sentence on the left, its control on the right (under them when `wide`). The
 * longer explanation is a tooltip on « ? ». Hidden while the search does not match its words. */
export function SetRow(props: {
  title: string;
  hint?: string;
  help?: string;
  /** More words the search finds it by. */
  words?: string;
  wide?: boolean;
  class?: string;
  status?: JSX.Element;
  children?: JSX.Element;
}) {
  const q = useContext(Query);
  const shown = () => !q() || fold(`${props.title} ${props.hint ?? ""} ${props.words ?? ""}`).includes(q());
  return (
    <div
      class={props.class ? `set-row ${props.class}` : "set-row"}
      classList={{ wide: props.wide }}
      hidden={!shown()}
    >
      <div class="set-lb">
        <span class="set-t">
          <b>{props.title}</b>
          <Show when={props.help}>
            {(h) => (
              <span class="set-help" role="img" tabindex="0" title={h()} aria-label={h()}>
                <Icon name="help" />
              </span>
            )}
          </Show>
        </span>
        <Show when={props.hint}>
          <small>{props.hint}</small>
        </Show>
        {props.status}
      </div>
      <Show when={props.children}>
        <div class="set-ct">{props.children}</div>
      </Show>
    </div>
  );
}

/** What is rarely changed, folded under « More settings »; the search opens it. */
export function More(props: { children: JSX.Element }) {
  const q = useContext(Query);
  const [open, setOpen] = createSignal(false);
  return (
    <div class="set-more">
      <div hidden={!open() && !q()}>{props.children}</div>
      <Show when={!q()}>
        <button type="button" class="set-more-b" aria-expanded={open()} onClick={() => setOpen(!open())}>
          <Icon name={open() ? "up" : "down"} />
          {open() ? t("set.fewer") : t("set.more_rows")}
        </button>
      </Show>
    </div>
  );
}

/** The settings of the daemon at one scope, and the one way they are changed. */
export interface Settings {
  scope: () => string;
  doc: () => SettingsDoc | undefined;
  failed: () => boolean;
  refetch: () => void;
  find: (key: string) => Setting | undefined;
  /** Writes `value`, or goes back to the inherited value when `null`. */
  commit: (s: Setting, value: SettingValue | null) => Promise<boolean>;
  /** Writes `value`, after a question when it lets me do more on my own. */
  request: (s: Setting, value: SettingValue) => void;
  asking: (key: string) => string | null;
  confirm: (key: string) => void;
  cancel: (key: string) => void;
}

export const SettingsCtx = createContext<Settings>();
export const useSettings = (): Settings => useContext(SettingsCtx) as Settings;

export function createSettings(scope: () => string): Settings {
  const [doc, { refetch, mutate }] = createResource(scope, load);
  const [asking, setAsking] = createSignal<Record<string, string | undefined>>({});
  const find = (key: string) =>
    doc()
      ?.sections.flatMap((x) => x.items)
      .find((x) => x.key === key);
  const patch = (key: string, value: SettingValue, modified: boolean) =>
    mutate((d) =>
      d
        ? {
            ...d,
            sections: d.sections.map((sec) => ({
              ...sec,
              items: sec.items.map((it) => (it.key === key ? { ...it, value, modified } : it)),
            })),
          }
        : d,
    );
  const write = (here: string, key: string, value: SettingValue | null) =>
    refusalQuiet(
      value ? { cmd: "set_setting", scope: here, key, value } : { cmd: "reset_setting", scope: here, key },
    );
  /** The common action line: the new value is on screen at once, the old one comes back when the daemon refuses, and
   * « Undo » stays a few seconds. Nothing is remounted, so the page does not move and the focus stays. */
  const commit = (s: Setting, value: SettingValue | null) => {
    const prev = { value: s.value, modified: s.modified };
    const here = scope();
    const title = words(s).title;
    return act({
      label: value ? t("settings.saved", { title }) : t("settings.reset_done", { title }),
      target: s.key,
      key: `setting:${here}:${s.key}`,
      apply: () => {
        if (value) patch(s.key, value, true);
        return () => patch(s.key, prev.value, prev.modified);
      },
      run: async () => {
        const why = await write(here, s.key, value);
        if (why === null) void refetch();
        return why?.split("\n")[0]?.slice(0, 140) ?? null;
      },
      undo: async () => {
        await write(here, s.key, prev.modified ? prev.value : null);
        void refetch();
      },
    });
  };
  const pending = new Map<string, SettingValue>();
  const ask = (key: string, text: string | undefined) => setAsking((m) => ({ ...m, [key]: text }));
  return {
    scope,
    doc,
    failed: () => !!doc.error,
    refetch: () => void refetch(),
    find,
    commit,
    request: (s, value) => {
      if (SENSITIVE.has(s.key) && value.t === "text" && !CAREFUL.has(value.v)) {
        const known = `settings.conf.${value.v}` as Key;
        ask(s.key, t(known) === known ? t("settings.conf.generic") : t(known));
        pending.set(s.key, value);
        return;
      }
      void commit(s, value);
    },
    asking: (key) => asking()[key] ?? null,
    confirm: (key) => {
      const s = find(key);
      const v = pending.get(key);
      pending.delete(key);
      ask(key, undefined);
      if (s && v) void commit(s, v);
    },
    cancel: (key) => {
      pending.delete(key);
      ask(key, undefined);
    },
  };
}

/** An on/off switch. */
export function Switch(props: { on: boolean; label: string; onToggle: (on: boolean) => void }) {
  return (
    <button
      class="av-sw"
      type="button"
      role="switch"
      aria-checked={props.on}
      aria-label={props.label}
      onClick={() => props.onToggle(!props.on)}
    />
  );
}

/** A whole number: − and + around the field, the unit after it, « Automatique » when tmrw can choose. */
function NumberField(props: { s: Setting; tx: SettingText; set: (v: SettingValue) => void }) {
  const c = () => props.s.control;
  const auto = () => props.s.value.t === "auto";
  const [bad, setBad] = createSignal(false);
  const unit = () => props.tx.unit ?? c().unit ?? "";
  const clamp = (n: number) => Math.min(c().max ?? 1e9, Math.max(c().min ?? 0, n));
  const shown = () => (auto() ? (c().auto ?? 0) : (num(props.s.value) ?? 0));
  const commit = (raw: string) => {
    const n = Number(raw);
    const ok = raw.trim() !== "" && Number.isInteger(n) && n >= (c().min ?? 0) && n <= (c().max ?? 1e9);
    setBad(!ok);
    if (ok) props.set({ t: "number", v: n });
  };
  return (
    <span class="av-num-w">
      <Show when={c().auto != null}>
        <button
          class="av-chip"
          type="button"
          aria-pressed={auto()}
          title={t("settings.auto_title")}
          onClick={() => {
            setBad(false);
            props.set(auto() ? { t: "number", v: c().auto ?? 0 } : { t: "auto" });
          }}
        >
          {t("settings.auto")}
        </button>
      </Show>
      <span class="av-num" classList={{ off: auto(), bad: bad() }}>
        <button
          type="button"
          aria-label={t("settings.dec")}
          disabled={auto()}
          onClick={() => props.set({ t: "number", v: clamp(shown() - (c().step ?? 1)) })}
        >
          −
        </button>
        <input
          type="text"
          inputmode="numeric"
          name={props.s.key}
          aria-label={props.tx.title}
          aria-invalid={bad()}
          disabled={auto()}
          value={auto() ? "" : shown()}
          placeholder={auto() ? `≈ ${shown()}` : (props.tx.placeholder ?? "")}
          onChange={(e) => commit(e.currentTarget.value)}
        />
        <button
          type="button"
          aria-label={t("settings.inc")}
          disabled={auto()}
          onClick={() => props.set({ t: "number", v: clamp(shown() + (c().step ?? 1)) })}
        >
          +
        </button>
      </span>
      <Show when={unit()}>
        <span class="av-unit">{unit()}</span>
      </Show>
      <Show when={bad()}>
        <span class="av-bad" role="alert">
          {t("settings.range", { min: c().min ?? 0, max: c().max ?? 0, unit: unit() ? ` ${unit()}` : "" })}
        </span>
      </Show>
    </span>
  );
}

/** A text, or an amount in dollars: the placeholder says what an empty field means. */
function TextField(props: {
  s: Setting;
  tx: SettingText;
  set: (v: SettingValue) => void;
  clear: () => void;
}) {
  const [bad, setBad] = createSignal(false);
  const amount = () => props.s.control.unit === "$";
  const commit = (raw: string) => {
    const v = raw.trim();
    if (!v) {
      setBad(false);
      if (props.s.modified) props.clear();
      return;
    }
    const ok = !amount() || (/^\d+([.,]\d+)?$/.test(v) && Number(v.replace(",", ".")) > 0);
    setBad(!ok);
    if (ok) props.set({ t: "text", v: v.replace(",", ".") });
  };
  return (
    <span class="av-txt">
      <span class="av-in" classList={{ bad: bad() }}>
        <input
          class={props.s.control.mono ? "mono" : ""}
          name={props.s.key}
          aria-label={props.tx.title}
          aria-invalid={bad()}
          value={text(props.s.value)}
          placeholder={props.tx.placeholder ?? ""}
          spellcheck={false}
          onChange={(e) => commit(e.currentTarget.value)}
        />
        <Show when={props.tx.unit ?? props.s.control.unit}>
          <span class="av-unit">{props.tx.unit ?? props.s.control.unit}</span>
        </Show>
      </span>
      <Show when={bad()}>
        <span class="av-bad" role="alert">
          {t("settings.amount")}
        </span>
      </Show>
    </span>
  );
}

/** A list of words: chips to remove, a field to add one. */
function Tags(props: { s: Setting; tx: SettingText; set: (v: SettingValue) => void }) {
  const items = () => list(props.s.value);
  const add = (el: HTMLInputElement) => {
    const v = el.value.trim();
    el.value = "";
    if (v && !items().includes(v)) props.set({ t: "list", v: [...items(), v] });
  };
  return (
    <span class="av-tags">
      <For each={items()}>
        {(tag) => (
          <span class="av-tag">
            {tag}
            <button
              type="button"
              aria-label={t("settings.remove", { v: tag })}
              onClick={() => props.set({ t: "list", v: items().filter((x) => x !== tag) })}
            >
              ×
            </button>
          </span>
        )}
      </For>
      <input
        class="av-add"
        name={props.s.key}
        aria-label={props.tx.title}
        placeholder={t("settings.add_ph")}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            add(e.currentTarget);
          }
        }}
        onChange={(e) => add(e.currentTarget)}
      />
    </span>
  );
}

function Control(props: { s: Setting; tx: SettingText; set: (v: SettingValue) => void; clear: () => void }) {
  const s = () => props.s;
  const c = () => s().control;
  const on = () => s().value.t === "bool" && (s().value as { v: boolean }).v;
  return (
    <>
      {c().kind === "switch" && (
        <Switch on={on()} label={props.tx.title} onToggle={(v) => props.set({ t: "bool", v })} />
      )}
      {c().kind === "seg" && (
        <div class="seg av-seg" role="radiogroup" aria-label={props.tx.title}>
          <For each={c().options}>
            {(o) => (
              <button
                type="button"
                role="radio"
                aria-checked={text(s().value) === o}
                onClick={() => props.set({ t: "text", v: o })}
              >
                {option(o)}
              </button>
            )}
          </For>
        </div>
      )}
      {c().kind === "select" && (
        <Select
          label={props.tx.title}
          value={text(s().value)}
          choices={c().options.map((o) => ({ value: o, label: option(o) }))}
          onPick={(v) => props.set({ t: "text", v })}
        />
      )}
      {c().kind === "text" && <TextField s={s()} tx={props.tx} set={props.set} clear={props.clear} />}
      {c().kind === "number" && <NumberField s={s()} tx={props.tx} set={props.set} />}
      {c().kind === "tags" && <Tags s={s()} tx={props.tx} set={props.set} />}
      {c().kind === "link" && (
        <a class="btn sm" href={href(c().link ?? "/")}>
          {text(s().value) || t("settings.open")}
        </a>
      )}
    </>
  );
}

/** What happens to a setting, on its row: saving, then saved or refused with the reason of the daemon and
 * « Retry »; or the question that comes first when it lets me do more on my own. */
export function StatusLine(props: {
  key: string;
  ask?: string | null;
  confirm?: () => void;
  cancel?: () => void;
}) {
  const refused = () => acts().find((a) => a.target === props.key && a.state === "refused");
  return (
    <>
      <Show when={props.ask}>
        {(text) => (
          <span class="av-st" data-k="ask" role="status">
            {text()}{" "}
            <button type="button" onClick={props.confirm}>
              {t("settings.confirm")}
            </button>{" "}
            <button type="button" onClick={props.cancel}>
              {t("settings.cancel")}
            </button>
          </span>
        )}
      </Show>
      <Show when={!props.ask && markOf(props.key)}>
        {(state) => (
          <span class="av-st" data-k={state()} role="status" aria-live="polite">
            {state() === "running" && t("settings.saving")}
            {state() === "done" &&
              `✓ ${RESTART.has(props.key) ? t("settings.next_start") : t("settings.saved_short")}`}
            {state() === "refused" && (
              <>
                {t("settings.refused_why", { why: refused()?.reason ?? "" })}{" "}
                <Show when={refused()}>
                  {(a) => (
                    <button type="button" onClick={() => retryAct(a().id)}>
                      {t("settings.retry")}
                    </button>
                  )}
                </Show>
              </>
            )}
          </span>
        )}
      </Show>
    </>
  );
}

/** The row of a setting of the daemon, when the scope has it. */
export function Field(props: { k: string; wide?: boolean }) {
  const st = useSettings();
  return (
    <Show when={st.find(props.k)}>
      {(s) => {
        const tx = () => words(s());
        const project = () => st.scope() !== "global";
        return (
          <SetRow
            title={tx().title}
            hint={tx().plain}
            help={tx().detail.replace(/`/g, "")}
            words={`${s().key} ${s().control.options.map(option).join(" ")}`}
            wide={props.wide || s().wide}
            status={
              <>
                <Show when={project() && s().modified}>
                  <span class="set-mod">
                    {t("settings.modified")} ·{" "}
                    <button type="button" onClick={() => void st.commit(s(), null)}>
                      {t("settings.reset")}
                    </button>
                  </span>
                </Show>
                <StatusLine
                  key={s().key}
                  ask={st.asking(s().key)}
                  confirm={() => st.confirm(s().key)}
                  cancel={() => st.cancel(s().key)}
                />
              </>
            }
          >
            <Control
              s={s()}
              tx={tx()}
              set={(v) => st.request(s(), v)}
              clear={() => void st.commit(s(), null)}
            />
          </SetRow>
        );
      }}
    </Show>
  );
}

/** Every setting of the daemon not shown elsewhere on the page. */
export function Rest(props: { placed: Set<string> }) {
  const st = useSettings();
  const keys = () =>
    (st.doc()?.sections ?? [])
      .flatMap((sec) => sec.items.map((it) => it.key))
      .filter((k) => !props.placed.has(k));
  return <For each={keys()}>{(k) => <Field k={k} />}</For>;
}

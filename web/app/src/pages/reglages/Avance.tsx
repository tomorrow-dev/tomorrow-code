import { createMemo, createSignal, For, Show } from "solid-js";
import { act, acts, markOf, retry as retryAct } from "../../activity/store";
import { refusal, state } from "../../data";
import type { Setting } from "../../gen/Setting";
import type { SettingsDoc } from "../../gen/SettingsDoc";
import type { SettingText } from "../../gen/SettingText";
import type { SettingValue } from "../../gen/SettingValue";
import { type Key, locale, t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { href, navigate, param } from "../../router";
import { AutonomyPicker } from "../../ui/Autonomy";
import { ErrorCard } from "../../ui/ErrorCard";
import { NoSource } from "../shared/NoSource";
import "./avance.css";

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
const text = (v: SettingValue): string =>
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

const sectionName = (sec: { name: string; name_en: string | null }) =>
  locale() === "en" && sec.name_en ? sec.name_en : sec.name;

/** An on/off switch. */
function Switch(props: { on: boolean; label: string; onToggle: (on: boolean) => void }) {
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
        <select
          class="av-select"
          aria-label={props.tx.title}
          value={text(s().value)}
          onChange={(e) => props.set({ t: "text", v: e.currentTarget.value })}
        >
          <For each={c().options}>
            {(o) => (
              <option value={o} selected={text(s().value) === o}>
                {option(o)}
              </option>
            )}
          </For>
        </select>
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

/** What happens to the setting, on the row itself: the common action line (saving, saved, refused with its reason and
 * « Retry »), or a question with the consequence first. */
function StatusLine(props: { key: string; ask: string | null; confirm: () => void; cancel: () => void }) {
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
                {`✕ ${t("settings.refused")} : ${refused()?.reason ?? ""}`}{" "}
                <Show when={refused()}>
                  {(a) => (
                    <>
                      <button type="button" onClick={() => retryAct(a().id)}>
                        {t("settings.retry")}
                      </button>
                      <Show when={a().fix}>
                        {(fix) => (
                          <>
                            {" "}
                            <button type="button" onClick={fix().run}>
                              {fix().label}
                            </button>
                          </>
                        )}
                      </Show>
                    </>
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

/** One setting: its title, one sentence, « En savoir plus » for the technical detail, and its control. */
function Row(props: {
  s: Setting;
  scope: string;
  ask: string | null;
  set: (v: SettingValue) => void;
  clear: () => void;
  confirm: () => void;
  cancel: () => void;
}) {
  const [open, setOpen] = createSignal(false);
  const tx = () => words(props.s);
  const level = () => props.s.key === "level" && props.scope !== "global";
  const project = () => props.scope !== "global";
  return (
    <div
      class="av-row"
      classList={{ wide: props.s.wide || level(), inline: props.s.control.kind === "switch" }}
      data-key={props.s.key}
    >
      <div class="av-lb">
        <b>{tx().title}</b>
        <span class="av-pl">
          {tx().plain}{" "}
          <span class="av-meta">
            <Show when={project() && props.s.modified}>
              <span class="av-mod">
                {t("settings.modified")} ·{" "}
                <button type="button" onClick={props.clear}>
                  {t("settings.reset")}
                </button>
              </span>
            </Show>
            <button class="av-more" type="button" aria-expanded={open()} onClick={() => setOpen(!open())}>
              {open() ? t("settings.learn_less") : t("settings.learn_more")}
            </button>
          </span>
        </span>
        <StatusLine key={props.s.key} ask={props.ask} confirm={props.confirm} cancel={props.cancel} />
        <Show when={open()}>
          <div class="av-detail">
            <p>{tx().detail}</p>
            <p class="mono">
              {t("settings.key")} : {props.s.key}
            </p>
          </div>
        </Show>
      </div>
      <div class="av-ct">
        {level() ? (
          <AutonomyPicker project={props.scope} note />
        ) : (
          <Control s={props.s} tx={tx()} set={props.set} clear={props.clear} />
        )}
      </div>
    </div>
  );
}

/** What the page above already shows in plain form: not repeated here at the user's scope. */
const COVERED = new Set([
  "lang",
  "prefersReducedMotion",
  "notifications.push.question",
  "notifications.push.batch",
  "cleanupPeriodDays",
]);

/** The technical form, under « Advanced »: every setting of the daemon with its title, one sentence and « Learn more »,
 * for the user or for one project. Rows are updated in place: the page never moves, the focus stays. */
export default function Avance() {
  const [scope, setScope] = createSignal(param("s") ?? param("project") ?? "global");
  const [doc, { refetch, mutate }] = createResource(scope, load);
  const [query, setQuery] = createSignal("");
  const [showFile, setShowFile] = createSignal(false);
  const [showPath, setShowPath] = createSignal(false);
  const [asking, setAsking] = createSignal<Record<string, string | undefined>>({});

  const q = () => query().trim().toLowerCase();
  const matches = (s: Setting, secName: string) => {
    const w = words(s);
    return `${w.title} ${w.plain} ${w.detail} ${s.key} ${secName} ${s.control.options.map(option).join(" ")}`
      .toLowerCase()
      .includes(q());
  };
  const shown = (s: Setting) => !(scope() === "global" && COVERED.has(s.key));
  const sections = createMemo(() =>
    (doc()?.sections ?? [])
      .map((sec) => ({
        ...sec,
        title: sectionName(sec),
        rows: sec.items.filter((it) => shown(it) && (!q() || matches(it, sectionName(sec)))),
      }))
      .filter((sec) => sec.rows.length > 0),
  );
  const secIds = createMemo(() => sections().map((x) => x.id));
  const secOf = (id: string) => sections().find((x) => x.id === id);
  const find = (key: string) =>
    doc()
      ?.sections.flatMap((x) => x.items)
      .find((x) => x.key === key);
  const scopeName = (id: string) =>
    id === "global"
      ? t("settings.scope_all")
      : (doc()
          ?.scopes.find((s) => s.id === id)
          ?.label.trim() ?? id);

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
    refusal(
      value ? { cmd: "set_setting", scope: here, key, value } : { cmd: "reset_setting", scope: here, key },
    );
  /** Writes `value` (or goes back to the inherited one when `null`) through the common action line: the new value is
   * on screen at once, the old one comes back when the daemon refuses, and « Undo » stays a few seconds. */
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
        void refetch();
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
  const request = (s: Setting, value: SettingValue) => {
    if (SENSITIVE.has(s.key) && value.t === "text" && !CAREFUL.has(value.v)) {
      const known = `settings.conf.${value.v}` as Key;
      ask(s.key, t(known) === known ? t("settings.conf.generic") : t(known));
      pending.set(s.key, value);
      return;
    }
    void commit(s, value);
  };
  const confirm = (key: string) => {
    const s = find(key);
    const v = pending.get(key);
    pending.delete(key);
    ask(key, undefined);
    if (s && v) void commit(s, v);
  };
  const cancel = (key: string) => {
    pending.delete(key);
    ask(key, undefined);
  };

  return (
    <div class="adv-form">
      <div class="av-top">
        <label class="av-q">
          <svg class="i" viewBox="0 0 24 24" aria-hidden="true">
            <circle cx="11" cy="11" r="7" />
            <path d="m21 21-4.3-4.3" />
          </svg>
          <input
            type="search"
            placeholder={t("settings.search")}
            aria-label={t("settings.search")}
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
          />
        </label>
        <Show when={(doc()?.scopes.length ?? 0) > 1}>
          <label class="av-scope">
            {t("settings.scope")}
            <select
              value={scope()}
              onChange={(e) => {
                setScope(e.currentTarget.value);
                navigate(`/settings?s=${encodeURIComponent(e.currentTarget.value)}`, {
                  replace: true,
                  project: e.currentTarget.value === "global" ? "" : e.currentTarget.value,
                });
              }}
            >
              <For each={doc()?.scopes ?? []}>
                {(s) => (
                  <option value={s.id} selected={s.id === scope()}>
                    {scopeName(s.id)}
                  </option>
                )}
              </For>
            </select>
          </label>
        </Show>
        <Show when={doc.error}>
          <ErrorCard what={t("set.what")} retry={() => void refetch()} />
        </Show>
        <Show when={doc()}>
          {(d) => (
            <p class="av-note">
              {d().scope.id === "global"
                ? t("settings.global_note")
                : d().scope.modified === 0
                  ? t("settings.own_none")
                  : d().scope.modified === 1
                    ? t("settings.own_one")
                    : t("settings.own_n", { n: d().scope.modified })}
              <Show when={d().scope.id !== "global"}>
                {" "}
                <button
                  class="av-more"
                  type="button"
                  aria-expanded={showPath()}
                  onClick={() => setShowPath(!showPath())}
                >
                  {t("settings.learn_more")}
                </button>
                <Show when={showPath()}>
                  <span class="av-detail mono">
                    {t("settings.where")} : {d().scope.file}
                  </span>
                </Show>
              </Show>
            </p>
          )}
        </Show>
      </div>

      <Show when={doc()?.needs_ticket_source}>
        {(p) => (
          <div class="card" style="padding:16px;margin-bottom:16px">
            <b class="strong">{t("settings.pilot_needs")}</b>
            <p class="muted" style="margin:4px 0 12px">
              {t("settings.pilot_needs_text", { project: p() })}
            </p>
            <NoSource
              project={
                state.projects.find((x) => x.id === p()) as NonNullable<
                  ReturnType<typeof state.projects.find>
                >
              }
            />
          </div>
        )}
      </Show>
      <For each={secIds()}>
        {(id) => (
          <section class="av-grp" id={`adv-${id}`}>
            <h3>{secOf(id)?.title}</h3>
            <div class="av-box">
              <For each={secOf(id)?.rows.map((r) => r.key) ?? []}>
                {(key) => (
                  <Show when={find(key)}>
                    <Row
                      s={find(key) as Setting}
                      scope={scope()}
                      ask={asking()[key] ?? null}
                      set={(v) => request(find(key) as Setting, v)}
                      clear={() => void commit(find(key) as Setting, null)}
                      confirm={() => confirm(key)}
                      cancel={() => cancel(key)}
                    />
                  </Show>
                )}
              </For>
            </div>
          </section>
        )}
      </For>
      <Show when={doc() && secIds().length === 0}>
        <p class="muted av-empty">{t("settings.no_match", { q: query() })}</p>
      </Show>
      <Show when={doc()?.toml}>
        <div class="av-file">
          <button
            class="av-more"
            type="button"
            aria-expanded={showFile()}
            onClick={() => setShowFile(!showFile())}
          >
            {t("settings.file")}
          </button>
          <Show when={showFile()}>
            <p class="muted">{t("settings.file_hint")}</p>
            <pre class="code file">{doc()?.toml}</pre>
          </Show>
        </div>
      </Show>
    </div>
  );
}

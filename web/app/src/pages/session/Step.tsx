import {
  createMemo,
  createSignal,
  For,
  type JSX,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
  untrack,
} from "solid-js";
import type { BodyPart } from "../../gen/BodyPart";
import type { DiffLine } from "../../gen/DiffLine";
import type { Step } from "../../gen/Step";
import { locale, t } from "../../i18n";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { litLines, Toks } from "./Markdown";
import { setDiffOpen, setPreviewPath } from "./previewState";
import { Rich } from "./Rich";
import { shortPaths } from "./store";

/** Side by side: a run of removed then added lines is paired row by row. */
export function splitSides(lines: DiffLine[]): [string, string][][] {
  const L: [string, string][] = [];
  const R: [string, string][] = [];
  for (let k = 0; k < lines.length; ) {
    const line = lines[k] as DiffLine;
    if (line.kind === "context") {
      L.push(["", line.text]);
      R.push(["", line.text]);
      k++;
      continue;
    }
    const d: string[] = [];
    const a: string[] = [];
    while (k < lines.length && lines[k]?.kind === "removed") d.push((lines[k++] as DiffLine).text);
    while (k < lines.length && lines[k]?.kind === "added") a.push((lines[k++] as DiffLine).text);
    for (let m = 0; m < Math.max(d.length, a.length); m++) {
      L.push(d[m] !== undefined ? ["d", ` ${d[m]?.slice(1)}`] : ["e", ""]);
      R.push(a[m] !== undefined ? ["a", ` ${a[m]?.slice(1)}`] : ["e", ""]);
    }
  }
  return [L, R];
}

/** Two columns, each highlighted for the language of `path` once `seen`. */
export function Split(props: { lines: DiffLine[]; path: string; seen?: boolean; hidden?: boolean }) {
  const sides = createMemo(() => splitSides(props.lines));
  const shown = () => props.seen !== false;
  const lit = [
    litLines(
      () => props.path,
      () => (shown() ? (sides()[0] ?? []).map((x) => x[1]) : null),
    ),
    litLines(
      () => props.path,
      () => (shown() ? (sides()[1] ?? []).map((x) => x[1]) : null),
    ),
  ];
  return (
    <div class="split" hidden={props.hidden}>
      <For each={sides()}>
        {(side, s) => (
          <div>
            <For each={side}>
              {([c, h], i) => (
                <span class={c}>
                  <Toks spans={lit[s()]?.()?.[i()]} text={h} />
                </span>
              )}
            </For>
          </div>
        )}
      </For>
    </div>
  );
}

/** The diff of an edit, colored for the language of `path` once it first shows. */
function Diff(props: { hunk: string; lines: DiffLine[]; path: string }) {
  let box!: HTMLDivElement;
  const [split, setSplit] = createSignal(false);
  const [seen, setSeen] = createSignal(false);
  onMount(() => {
    const io = new IntersectionObserver(([e]) => {
      if (!e?.isIntersecting) return;
      setSeen(true);
      io.disconnect();
    });
    io.observe(box);
    onCleanup(() => io.disconnect());
  });
  const cls = (k: DiffLine["kind"]) => (k === "added" ? "a" : k === "removed" ? "d" : "");
  const lit = litLines(
    () => props.path,
    () => (seen() && !split() ? props.lines.map((l) => l.text) : null),
  );
  const added = () => props.lines.filter((l) => l.kind === "added").length;
  const removed = () => props.lines.filter((l) => l.kind === "removed").length;
  return (
    <div class="diffbox" ref={box}>
      <p class="diff-said">{t("session.diff_said", { a: added(), d: removed() })}</p>
      <div class="diff-tools">
        <div class="seg" role="group" aria-label={t("session.diff_view")}>
          <button type="button" aria-pressed={!split()} onClick={() => setSplit(false)}>
            {t("session.diff_unified")}
          </button>
          <button type="button" aria-pressed={split()} onClick={() => setSplit(true)}>
            {t("session.diff_split")}
          </button>
        </div>
      </div>
      <pre class="diff" hidden={split()}>
        <span class="hunk">{props.hunk}</span>
        <For each={props.lines}>
          {(l, i) => (
            <span class={cls(l.kind)}>
              <Toks spans={lit()?.[i()]} text={l.text} />
            </span>
          )}
        </For>
      </pre>
      <Split lines={props.lines} path={props.path} seen={seen() && split()} hidden={!split()} />
    </div>
  );
}

/** An output past twelve lines shows its head, then all of it on demand; it never scrolls inside the feed. */
function Clamp(props: { lines: number; children: JSX.Element }) {
  const [all, setAll] = createSignal(false);
  const long = () => props.lines > 12;
  return (
    <div class="clamp" classList={{ cut: long() && !all() }}>
      {props.children}
      <Show when={long()}>
        <button class="raw-toggle" type="button" onClick={() => setAll(!all())}>
          {all() ? t("session.show_less") : t("session.show_all")}
        </button>
      </Show>
    </div>
  );
}

function Raw(props: { text: string }) {
  const [shown, setShown] = createSignal(false);
  return (
    <>
      <button class="raw-toggle" type="button" onClick={() => setShown(!shown())}>
        {shown() ? t("session.raw_hide") : t("session.raw_show")}
      </button>
      <Show when={shown()}>
        <Clamp lines={props.text.split("\n").length}>
          <pre class="code raw">{props.text}</pre>
        </Clamp>
      </Show>
    </>
  );
}

/** One part of a step's body; `path`, the file the step read or changed, colors its diffs. */
export function Part(props: { p: BodyPart; path?: string }) {
  return (
    <Switch>
      <Match when={props.p.part === "text" ? (props.p as Extract<BodyPart, { part: "text" }>) : null}>
        {(x) => (
          <p>
            <Rich text={x().text} />
          </p>
        )}
      </Match>
      <Match when={props.p.part === "raw" ? (props.p as Extract<BodyPart, { part: "raw" }>) : null}>
        {(x) => <Raw text={x().text} />}
      </Match>
      <Match when={props.p.part === "diff" ? (props.p as Extract<BodyPart, { part: "diff" }>) : null}>
        {(x) => <Diff hunk={x().hunk} lines={x().lines} path={props.path ?? x().hunk} />}
      </Match>
      <Match when={props.p.part === "terminal" ? (props.p as Extract<BodyPart, { part: "terminal" }>) : null}>
        {(x) => (
          <Clamp lines={x().lines.length}>
            <pre class="code term">
              <For each={x().lines}>
                {(l) => (
                  <>
                    {l.kind === "plain" ? l.text : <span class={`ln-${l.kind}`}>{l.text}</span>}
                    {"\n"}
                  </>
                )}
              </For>
            </pre>
          </Clamp>
        )}
      </Match>
      <Match when={props.p.part === "refused" ? (props.p as Extract<BodyPart, { part: "refused" }>) : null}>
        {(x) => (
          <p class="refused">
            {t(`session.refused_${x().by}` as never)}
            <Show when={x().detail}>
              {" "}
              · <code>{x().detail}</code>
            </Show>
          </p>
        )}
      </Match>
      <Match when={props.p.part === "allowed" ? (props.p as Extract<BodyPart, { part: "allowed" }>) : null}>
        {(x) => (
          <p class="allowed">
            {t("session.allowed_judge")} · {x().reason}
          </p>
        )}
      </Match>
      <Match
        when={props.p.part === "open_file" ? (props.p as Extract<BodyPart, { part: "open_file" }>) : null}
      >
        {(x) => (
          <button class="raw-toggle" type="button" onClick={() => setPreviewPath(x().path)}>
            {t("session.open_file")}
          </button>
        )}
      </Match>
    </Switch>
  );
}

const VERBS = {
  Read: "session.v_read",
  Edit: "session.v_edit",
  Write: "session.v_edit",
  Grep: "session.v_search",
  Glob: "session.v_search",
  Bash: "session.v_run",
} as const;

/** « Edit `a.rs` » said as a sentence: « Changed `a.rs` ». Other titles are left as they are. */
export function plainStep(title: string): string {
  const m = /^(Read|Edit|Write|Grep|Glob|Bash)\b\s*([\s\S]*)$/.exec(title);
  return m ? `${t(VERBS[m[1] as keyof typeof VERBS])} ${m[2]}`.trim() : title;
}

/** The path a read or an edit step names: the first `quoted` part of its title, else the title. */
export const editPath = (step: Step) => /`([^`]+)`/.exec(step.title)?.[1] ?? step.title;

const copy = (text: string) =>
  void navigator.clipboard?.writeText(text).then(() => toast(t("session.insp.copied")));

/** What a tool call printed, as text: its terminal lines and raw output. */
const outputOf = (step: Step): string =>
  step.body
    .map((p) =>
      p.part === "terminal" ? p.lines.map((l) => l.text).join("\n") : p.part === "raw" ? p.text : "",
    )
    .filter(Boolean)
    .join("\n");

/**
 * The actions of a tool call (ADR 0024): copy its command and its output; on a file it read or changed, open the file
 * and copy its path.
 */
export const stepActs = defineActions("tool", (step: Step): Act[] => {
  const out: Act[] = [];
  if (step.kind === "read" || step.kind === "edit") {
    const path = editPath(step);
    out.push(
      { id: "open", label: t("session.open_file"), icon: "file", run: () => setPreviewPath(path) },
      { id: "copy_path", label: t("session.copy_path"), icon: "clip", run: () => copy(path) },
    );
    if (step.kind === "edit")
      out.splice(1, 0, {
        id: "diff",
        label: t("session.diff.see"),
        icon: "branch",
        run: () => setDiffOpen({ from: "steps", path }),
      });
  }
  if (step.kind === "bash")
    out.push({
      id: "copy_cmd",
      label: t("session.copy_cmd"),
      icon: "terminal",
      run: () => copy(step.title.replace(/^Bash\s*/, "")),
    });
  const output = outputOf(step);
  if (output)
    out.push({ id: "copy_out", label: t("session.copy_out"), icon: "clip", run: () => copy(output) });
  return out;
});

/** A tool call holds on one folded line; a click or ctrl+o opens it. A failure stays open (spec 5.6). The state is
 * then the user's. */
export function StepView(props: { step: Step }) {
  const open = untrack(() => props.step.status === "failed");
  const side = () => {
    const s = props.step;
    if (s.added || s.removed) {
      return (
        <span class="side">
          <Show when={s.added}>
            <span class="plus">+{s.added}</span>
          </Show>
          <Show when={s.removed}>
            <span class="minus">−{s.removed}</span>
          </Show>
        </span>
      );
    }
    if (!s.summary || /^0 m?s$/.test(s.summary))
      return s.status === "running" ? (
        <span class="side">
          <span class="st run" />
        </span>
      ) : null;
    const parts = s.summary.split(" · ");
    if (s.kind === "bash" && parts.length > 1) {
      return (
        <span class="side">
          <span class={s.status === "failed" ? "bad" : "ok"}>{parts[0]}</span>
          <span class="num">{parts.slice(1).join(" · ")}</span>
        </span>
      );
    }
    return <span class="side num">{s.summary}</span>;
  };
  const menu = useActionMenu<Step>(stepActs);
  return (
    <>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={stepActs(m().of)} close={menu.close} />}
      </Show>
      <details class={`z k-${props.step.kind}`} open={open}>
        <summary {...menu.on(props.step)}>
          <span class="what">
            <Show
              when={props.step.heading}
              fallback={<Rich text={shortPaths(plainStep(props.step.title))} flat />}
            >
              {(h) => (
                <>
                  {h()[locale()]}
                  <Show when={props.step.title}>
                    <span class="detail">
                      <Rich text={shortPaths(props.step.title)} flat />
                    </span>
                  </Show>
                </>
              )}
            </Show>
          </span>
          {side()}
        </summary>
        <div class="body">
          <For each={props.step.body}>
            {(p) => <Part p={p} path={props.step.kind === "edit" ? editPath(props.step) : undefined} />}
          </For>
        </div>
      </details>
    </>
  );
}

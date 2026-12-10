import { createEffect, For } from "solid-js";
import { loadStrings, t } from "../i18n";
import { ALL_PAGES } from "../nav";
import { keysOpen, setKeysOpen } from "../ui";

/** `?` outside a field: the keys of the client, those of every page and those of a session. */
export function KeyHelp() {
  const close = () => setKeysOpen(false);
  createEffect(() => {
    if (keysOpen()) void loadStrings("backlog");
  });
  const rows = (): [string, string][] => [
    ["Ctrl K", t("keys.palette")],
    ["n", t("keys.new")],
    ["Alt A", t("act.title")],
    ...ALL_PAGES.filter((p) => p.key).map((p): [string, string] => [`g ${p.key}`, t(p.label)]),
    ["J K", `${t("queue.title")} : ${t("queue.hint_browse")}`],
    ["↵", `${t("queue.title")} : ${t("queue.hint_open")}`],
    ["X", `${t("queue.title")} : ${t("queue.hint_select")}`],
    ["A", `${t("queue.title")} : ${t("queue.hint_accept")}`],
    ["C", `${t("keys.work")} : ${t("keys.work_create")}`],
    ["J K ← ↑ ↓ →", `${t("keys.work")} : ${t("keys.work_walk")}`],
    ["↵ · E", `${t("keys.work")} : ${t("keys.work_open")}`],
    ["X", `${t("keys.work")} : ${t("keys.work_mark")}`],
    ["1 2 3", `${t("keys.work")} : ${t("keys.work_state")}`],
    ["⇧ J · ⇧ K", `${t("keys.work")} : ${t("keys.work_rank")}`],
    ["/", `${t("keys.work")} : ${t("keys.work_filter")}`],
    ["V", `${t("keys.work")} : ${t("keys.work_view")}`],
    ["A L R M", `${t("keys.work")} : ${t("keys.work_triage")}`],
    ["J K · P", `${t("nav.autonomy")} : ${t("keys.autonomy")}`],
    ["p", t("keys.panel")],
    ["o", t("keys.inspect")],
    ["t", t("keys.plan")],
    ["Alt T · Ctrl T", t("keys.tasks")],
    ["Ctrl O", t("keys.unfold")],
    ["⇧ Tab", t("keys.mode")],
    ["Ctrl R", t("keys.history")],
    ["Ctrl G", t("keys.full")],
    ["Alt ↵", t("keys.strict")],
    ["r · u · s", t("keys.interrupted")],
    ["e", t("keys.edit_plan")],
    ["/", t("keys.search")],
    [t("keys.esc"), t("keys.esc_what")],
    [`${t("keys.esc")} ${t("keys.esc")}`, t("keys.rewind")],
    ["?", t("keys.help")],
  ];
  return (
    <div class="scrim" hidden={!keysOpen()} onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="palette keyhelp" role="dialog" aria-label={t("keys.title")}>
        <p class="keyhelp-title">{t("keys.title")}</p>
        <ul>
          {/* Keyed by their text: a list recomputed the same keeps its rows. */}
          <For each={rows().map(([key, what]) => `${key}\t${what}`)}>
            {(row) => (
              <li>
                <kbd>{row.split("\t")[0]}</kbd>
                <span>{row.split("\t")[1]}</span>
              </li>
            )}
          </For>
        </ul>
      </div>
    </div>
  );
}

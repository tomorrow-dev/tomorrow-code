import { createEffect, createSignal, For } from "solid-js";
import { type Key, loadStrings, t } from "../i18n";
import { ALL_PAGES } from "../nav";
import { project } from "../router";
import { keysOpen, setKeysOpen } from "../ui";
import { Icon } from "./Icon";

/** `?` outside a field: the keys of the client, grouped by where they act. */
export function KeyHelp() {
  const close = () => setKeysOpen(false);
  // The keys of Work are words of the Work page: the help shows once they are there, never their raw keys.
  const [ready, setReady] = createSignal(false);
  createEffect(() => {
    if (keysOpen()) void loadStrings("backlog").then(() => setReady(true));
  });
  const groups = (): [Key, [string, string][]][] => [
    [
      "keys.g.everywhere",
      [
        ["Ctrl K", t("keys.palette")],
        ["C", t("keys.new")],
        ["Alt A", t("act.title")],
        ["/", t("keys.search")],
        [t("keys.esc"), t("keys.esc_what")],
        ["?", t("keys.help")],
      ],
    ],
    [
      "palette.go",
      ALL_PAGES.filter((p) => p.key && (p.id !== "code" || project())).map((p): [string, string] => [
        `g ${p.key}`,
        t(p.label),
      ]),
    ],
    [
      "keys.g.decisions",
      [
        ["J K", t("queue.hint_browse")],
        ["↵", t("queue.hint_open")],
        ["X", t("queue.hint_select")],
        ["A", t("queue.hint_accept")],
        ["e", t("keys.edit_plan")],
      ],
    ],
    [
      "keys.work",
      [
        ["C", t("keys.work_create")],
        ["J K ← ↑ ↓ →", t("keys.work_walk")],
        ["↵ · E", t("keys.work_open")],
        ["X", t("keys.work_mark")],
        ["1 2 3", t("keys.work_state")],
        ["⇧ J · ⇧ K", t("keys.work_rank")],
        ["/", t("keys.work_filter")],
        ["V", t("keys.work_view")],
        ["A L R M", t("keys.work_triage")],
      ],
    ],
    ["nav.autonomy", [["J K · P", t("keys.autonomy")]]],
    [
      "keys.g.session",
      [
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
        [`${t("keys.esc")} ${t("keys.esc")}`, t("keys.rewind")],
      ],
    ],
  ];
  return (
    <div
      class="scrim"
      hidden={!keysOpen() || !ready()}
      onClick={(e) => e.target === e.currentTarget && close()}
    >
      <div class="palette keyhelp" role="dialog" aria-label={t("keys.title")}>
        <div class="keyhelp-head">
          <p class="keyhelp-title">{t("keys.title")}</p>
          <button class="btn ghost icon sm" type="button" title={t("keys.close")} onClick={close}>
            <Icon name="x" />
          </button>
        </div>
        <div class="keyhelp-body">
          <For each={groups()}>
            {([title, rows]) => (
              <section>
                <h3>{t(title)}</h3>
                <ul>
                  <For each={rows}>
                    {([key, what]) => (
                      <li>
                        <kbd>{key}</kbd>
                        <span>{what}</span>
                      </li>
                    )}
                  </For>
                </ul>
              </section>
            )}
          </For>
        </div>
      </div>
    </div>
  );
}

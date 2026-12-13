import { createEffect, For, Show } from "solid-js";
import { t } from "../i18n";
import { MORE, mainPages, SETTINGS } from "../nav";
import { href, path, project } from "../router";
import { moreOpen, setMoreOpen, setPaletteOpen } from "../ui";
import { Icon } from "./Icon";
import { askFilled, moreShown } from "./Rail";
import { scopedProject } from "./scope";

/** Mobile "More" sheet: every page, grouped like the rail, with the palette search on top. */
export function MoreSheet() {
  const close = () => setMoreOpen(false);
  createEffect(() => {
    if (moreOpen()) askFilled(scopedProject());
  });
  const groups = () => [
    { label: "", pages: [...mainPages(project()), SETTINGS] },
    { label: t("nav.more"), pages: moreShown(MORE, (p) => path() === p.path) },
  ];
  return (
    <Show when={moreOpen()}>
      <div class="scrim" onClick={close} />
      <div class="more-sheet" role="dialog" aria-modal="true" aria-label={t("nav.more")}>
        <button
          class="more-search"
          type="button"
          onClick={() => {
            close();
            setPaletteOpen(true);
          }}
        >
          <Icon name="search" />
          {t("palette.placeholder")}
        </button>
        <For each={groups()}>
          {(g) => (
            <section>
              <Show when={g.label}>
                <div class="nav-grp">{g.label}</div>
              </Show>
              <For each={g.pages}>
                {(p) => (
                  <a href={href(p.path)} onClick={close}>
                    <Icon name={p.icon} />
                    {t(p.label)}
                  </a>
                )}
              </For>
            </section>
          )}
        </For>
      </div>
    </Show>
  );
}

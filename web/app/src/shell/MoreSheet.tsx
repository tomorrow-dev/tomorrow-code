import { For, Show } from "solid-js";
import { t } from "../i18n";
import { ATELIER, BUILD, PILOT } from "../nav";
import { href, project } from "../router";
import { moreOpen, setMoreOpen, setPaletteOpen } from "../ui";
import { Icon } from "./Icon";

/** Mobile "More" sheet: every page, grouped like the rail, with the palette search on top. */
export function MoreSheet() {
  const close = () => setMoreOpen(false);
  const groups = () => [
    { label: t("nav.pilot"), pages: PILOT },
    {
      label: t("nav.atelier"),
      pages: project() ? [...ATELIER.slice(0, 4), ...BUILD, ...ATELIER.slice(4)] : ATELIER,
    },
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
              <div class="nav-grp">{g.label}</div>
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

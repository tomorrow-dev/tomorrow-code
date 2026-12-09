import { For } from "solid-js";
import { state } from "../data";
import { projectName } from "../format";
import { t } from "../i18n";
import { href } from "../router";

const RECENT = 2;

/** The page of an address that leads nowhere: said plainly, with the way back and the last projects. */
export default function Stub() {
  return (
    <main class="page">
      <header class="page-head">
        <div>
          <h1>{t("page.missing")}</h1>
          <p class="head-sub">{t("page.missing_hint")}</p>
        </div>
      </header>
      <div class="box">
        <div class="calm">
          <a class="btn primary" href={href("/")}>
            {t("page.home")}
          </a>
          <button
            class="btn"
            type="button"
            onClick={() => document.querySelector<HTMLInputElement>(".tell input")?.focus()}
          >
            {t("page.find")}
          </button>
          <For each={state.projects.slice(0, RECENT)}>
            {(p) => (
              <a class="btn ghost" href={href("/", p.id)}>
                <span class={`pdot p${p.color}`} /> {projectName(p.id)}
              </a>
            )}
          </For>
        </div>
      </div>
    </main>
  );
}

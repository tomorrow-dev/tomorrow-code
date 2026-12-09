import { t } from "../i18n";
import { href } from "../router";

/** The page of an address that leads nowhere: said plainly, with the way back. */
export default function Stub() {
  return (
    <main class="page">
      <header class="page-head">
        <div>
          <h1>{t("page.missing")}</h1>
        </div>
      </header>
      <div class="box">
        <div class="calm">
          <a class="btn primary" href={href("/")}>
            {t("nav.view")}
          </a>
        </div>
      </div>
    </main>
  );
}

import { render } from "solid-js/web";
import { installClientErrors } from "./clientErrors";
import { start, watchVisibility } from "./data";
import { initLocale, t } from "./i18n";
import { offerPush } from "./push";
import { interceptLinks } from "./router";
import { Shell } from "./shell/Shell";
import { applyTheme, theme } from "./theme";
import { installTips } from "./tip";
import "./styles.css";
import { http } from "./net";

installClientErrors();
applyTheme(theme());
interceptLinks();
installTips();
watchVisibility();

/** The name of this device for the list of Settings, `Brave · Linux`: read as « Brave on Linux » in each language. */
function deviceName(): string {
  const ua = navigator.userAgent;
  const app =
    "brave" in navigator
      ? "Brave"
      : /Edg\//.test(ua)
        ? "Edge"
        : /OPR\//.test(ua)
          ? "Opera"
          : /Firefox\//.test(ua)
            ? "Firefox"
            : /Chrome\//.test(ua)
              ? "Chrome"
              : /Safari\//.test(ua)
                ? "Safari"
                : "Browser";
  const os = /Android/.test(ua)
    ? "Android"
    : /iPhone|iPad/.test(ua)
      ? "iOS"
      : /Mac OS X/.test(ua)
        ? "macOS"
        : /Windows/.test(ua)
          ? "Windows"
          : /Linux/.test(ua)
            ? "Linux"
            : "";
  return os ? `${app} · ${os}` : app;
}

// The pairing link `/pair#<code>`: the code buys the cookie of this device, then the app opens.
async function pairHere(): Promise<boolean> {
  const code = location.hash.slice(1);
  const shell = new URLSearchParams(location.search).get("shell") === "1";
  const phone = !shell && /android|iphone|ipad/i.test(navigator.userAgent);
  const res = await http("/api/pair", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      code,
      name: shell ? "Desktop" : deviceName(),
      kind: phone ? "phone" : "laptop",
    }),
  });
  if (res.ok) {
    offerPush();
    const next = new URLSearchParams(location.search).get("next") ?? "";
    location.replace(next.startsWith("/") && !next.startsWith("//") ? next : "/");
    return true;
  }
  await initLocale();
  document.body.textContent = t("pair.invalid");
  return false;
}

const root = document.getElementById("app");
if (root && location.pathname === "/pair") {
  await pairHere();
} else if (root) {
  await initLocale();
  // One app per page, whatever runs this module again. The « second app » the audit saw under the first (its offline
  // banner and its sidebar header twice) was not one: the module runs once (one URL, one evaluation), a page offline
  // holds a single `.app` and no scroll. Its capture was 38 px taller than its window (862 px, the rail ends there),
  // and the browser filled the strip past the window with the top of the page.
  if (!root.firstElementChild) {
    render(() => <Shell />, root);
    void start();
    const splash = document.getElementById("splash");
    splash?.classList.add("out");
    setTimeout(() => splash?.remove(), 200);
    if (import.meta.env.PROD && "serviceWorker" in navigator) void navigator.serviceWorker.register("/sw.js");
  }
}

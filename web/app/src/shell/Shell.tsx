import {
  type Component,
  createEffect,
  lazy,
  Match,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
} from "solid-js";
import { Activity, Bell } from "../activity/Activity";
import { closeActivity, toggleActivity } from "../activity/store";
import { loadState, online, waiting, working } from "../data";
import { loadStrings, type Namespace, t } from "../i18n";
import { ALL_PAGES } from "../nav";
import View from "../pages/view/View";
import { pushOffered } from "../push";
import { navigate, param, path, project } from "../router";
import { cycleTheme } from "../theme";
import {
  keysOpen,
  newProjectOpen,
  paletteOpen,
  phone,
  setContextOpen,
  setKeysOpen,
  setMoreOpen,
  setPaletteOpen,
} from "../ui";
import { Ask } from "./Ask";
import { Banners } from "./Banners";
import { ContextMenu } from "./ContextMenu";
import { setFavicon } from "./favicon";
import { KeyHelp } from "./KeyHelp";
import { MoreSheet } from "./MoreSheet";

import { Rail } from "./Rail";
import { inScopeCounts } from "./scope";
import { TabBar } from "./TabBar";
import { Toasts } from "./Toasts";

const Palette = lazy(() => Promise.all([loadStrings("backlog"), import("./Palette")]).then(([, m]) => m));
const NewProject = lazy(() =>
  Promise.all([loadStrings("onboarding"), import("./NewProject")]).then(([, m]) => m),
);
const Tell = lazy(() =>
  Promise.all([loadStrings("backlog"), import("../pages/backlog/Tell")]).then(([, m]) => m),
);
const Stub = lazy(() => import("../pages/Stub"));
const PushOffer = lazy(() => import("./PushOffer"));
const Tour = lazy(() => import("./Tour"));
/** A lazy page: its code and its strings arrive together. */
const page = (ns: Namespace | Namespace[], load: () => Promise<{ default: Component }>) =>
  lazy(() => Promise.all([loadStrings(ns), load()]).then(([, m]) => m));
const Sessions = page(["sessions", "doing"], () => import("../pages/sessions/Sessions"));
const SessionPage = page(["session", "doing"], () => import("../pages/session/SessionPage"));
const Autonomy = page(["autonomy", "doing"], () => import("../pages/autonomy/Autonomy"));
const Work = page(["backlog", "doing"], () => import("../pages/backlog/Work"));
const Capacity = page(["capacity", "onboarding"], () => import("../pages/capacity/Capacity"));
const Journal = page(["journal", "onboarding"], () => import("../pages/journal/Journal"));
const Artifacts = page([], () => import("../pages/artifacts/Artifacts"));
const Prs = page(["prs", "session"], () => import("../pages/prs/Prs"));
const DeliveryPage = page(["prs", "session"], () => import("../pages/delivery/Delivery"));
const ExtensionsPage = page("extensions", () => import("../pages/extensions/Extensions"));
const Settings = page(
  ["settings", "system", "extensions", "goals", "onboarding"],
  () => import("../pages/settings/Settings"),
);
const NewSession = page("newSession", () => import("../pages/new/NewSession"));
const Code = page("code", () => import("../pages/code/Code"));
const SetupPage = page("onboarding", () => import("../pages/setup/Setup"));

/** Old addresses (French, or merged into another page): bookmarks, the installed app and sent notifications still land. */
const MOVED: Record<string, string> = {
  "/en-cours": "/sessions?filter=running",
  "/running": "/sessions?filter=running",
  "/autonomie": "/autonomy",
  "/objectifs": "/autonomy",
  "/objectif": "/autonomy",
  "/tickets": "/autonomy",
  "/travail": "/work",
  "/kanban": "/work?v=board",
  "/roadmap": "/work?v=timeline",
  "/capacite": "/capacity",
  "/livraison": "/delivery",
  "/reglages": "/settings",
  "/projets": "/settings/projects",
  "/projects": "/settings/projects",
  "/systeme": "/settings/system",
  "/system": "/settings/system",
  "/permissions": "/settings/permissions",
  "/nouvelle": "/new",
  "/mise-en-place": "/setup",
  "/demarrer": "/",
  "/start": "/",
};

/** Replaces an old address with its new one, keeping its parameters and its anchor. */
function Redirect(props: { to: string }) {
  createEffect(() => {
    const next = new URL(props.to, location.origin);
    for (const [k, v] of new URLSearchParams(location.search))
      if (!next.searchParams.has(k)) next.searchParams.set(k, v);
    navigate(next.pathname + next.search + location.hash, { replace: true });
  });
  return <main class="page" />;
}

const typing = (el: EventTarget | null) =>
  el instanceof HTMLElement && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));

function useShortcuts() {
  let chord = 0;
  const onKey = (e: KeyboardEvent) => {
    // Ctrl K opens the palette from anywhere, a field included, as in every app that has one.
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      setPaletteOpen(true);
      return;
    }
    if (e.altKey && e.code === "KeyA" && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      toggleActivity();
      return;
    }
    if (e.key === "Escape") {
      closeActivity();
      setKeysOpen(false);
      setPaletteOpen(false);
      setMoreOpen(false);
      setContextOpen(false);
      return;
    }
    if (typing(e.target) || e.ctrlKey || e.metaKey || e.altKey) return;
    if (chord && Date.now() - chord < 800) {
      chord = 0;
      const page = ALL_PAGES.find((p) => p.key === e.key && (p.id !== "code" || project()));
      if (page) {
        e.preventDefault();
        navigate(page.path);
      }
      return;
    }
    // Only a real « ? » typed on the page opens the help: not a repeat, not a key an extension or a
    // dictation sends, not one aimed at a button or a link the person just clicked.
    if (e.key === "?") {
      if (!e.isTrusted || e.repeat || (e.target instanceof Element && e.target.closest("button, a, [role]")))
        return;
      e.preventDefault();
      setKeysOpen(!keysOpen());
    } else if (e.key === "g") chord = Date.now();
    else if (e.key === "n" || (e.key === "c" && path() !== "/work")) {
      e.preventDefault();
      navigate("/new");
    }
  };
  onMount(() => document.addEventListener("keydown", onKey));
  onCleanup(() => document.removeEventListener("keydown", onKey));
}

/** Living indicators: tab title, icon badge and favicon follow the waiting decisions and working agents. The icon
 * badge counts every project: it is the device's. */
function useIndicators() {
  createEffect(() => {
    // The count of the tab is the one of the sidebar: the project in view, questions only.
    const asks = inScopeCounts.waiting();
    document.title = asks > 0 ? t("doc.title_waiting", { n: asks }) : t("app.name");
    const nav = navigator as Navigator & {
      setAppBadge?: (n?: number) => Promise<void>;
      clearAppBadge?: () => Promise<void>;
    };
    if (waiting() > 0) void nav.setAppBadge?.(waiting());
    else void nav.clearAppBadge?.();
  });
  createEffect(() => setFavicon(working() > 0));
  // Skeleton loading: the real layout stays, its blocks turn into shimmering placeholders until the first snapshot.
  createEffect(() => {
    document.body.classList.toggle("state-loading", loadState() === "loading");
    document.body.classList.toggle("state-error", loadState() === "error");
    document.body.classList.toggle("offline", loadState() === "ready" && !online());
  });
}

export function Shell() {
  useShortcuts();
  useIndicators();
  return (
    <div class="app">
      <Rail />
      <div class="main">
        <Show when={phone() && path() !== "/session" && path() !== "/code"}>
          <header class="m-top">
            <ContextMenu />
            <Bell />
          </header>
        </Show>
        <Banners />
        <Show when={loadState() === "loading"}>
          <div class="wait-word" role="status">
            {t("state.loading")}…
          </div>
        </Show>
        <Show when={path() === "/work"}>
          <Suspense>
            <Tell />
          </Suspense>
        </Show>
        <Show when={pushOffered()}>
          <Suspense>
            <PushOffer />
          </Suspense>
        </Show>
        <Suspense fallback={<main class="page" aria-busy="true" data-wait={`${t("state.loading")}…`} />}>
          <Switch fallback={<Stub />}>
            <Match when={path() === "/"}>
              <View />
            </Match>
            <Match when={path() === "/sessions"}>
              <Sessions />
            </Match>
            <Match when={path() === "/session"}>
              <SessionPage />
            </Match>
            <Match when={path() === "/autonomy"}>
              <Autonomy />
            </Match>
            <Match when={path() === "/work"}>
              <Work />
            </Match>
            <Match when={path() === "/capacity"}>
              <Capacity />
            </Match>
            <Match when={path() === "/journal"}>
              <Journal />
            </Match>
            <Match when={path() === "/artifacts"}>
              <Artifacts />
            </Match>
            <Match when={path() === "/pull-requests"}>
              <Prs />
            </Match>
            <Match when={path() === "/delivery" && param("pr")}>
              <DeliveryPage />
            </Match>
            <Match when={path() === "/delivery"}>
              <Redirect to="/pull-requests" />
            </Match>
            <Match when={path() === "/extensions"}>
              <ExtensionsPage />
            </Match>
            <Match when={path() === "/settings" || path().startsWith("/settings/")}>
              <Settings />
            </Match>
            <Match when={path() === "/new"}>
              <NewSession />
            </Match>
            <Match when={path() === "/code"}>
              <Code />
            </Match>
            <Match when={path() === "/setup"}>
              <SetupPage />
            </Match>
            <Match when={MOVED[path()]}>{(to) => <Redirect to={to()} />}</Match>
          </Switch>
        </Suspense>
        <TabBar />
      </div>
      <MoreSheet />
      <KeyHelp />
      <Show when={paletteOpen()}>
        <Palette />
      </Show>
      <Show when={newProjectOpen()}>
        <Suspense>
          <NewProject />
        </Suspense>
      </Show>
      <Ask />
      <Tour />
      <Toasts />
      <Activity />
    </div>
  );
}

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
import { Activity } from "../activity/Activity";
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
  setContextOpen,
  setKeysOpen,
  setMoreOpen,
  setPaletteOpen,
} from "../ui";
import { Ask } from "./Ask";
import { Banners } from "./Banners";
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
const Running = page(["sessions", "doing"], () => import("../pages/sessions/Running"));
const Autonomie = page(["autonomy", "doing"], () => import("../pages/autonomie/Autonomie"));
const Travail = page(["backlog", "doing"], () => import("../pages/backlog/Travail"));
const Capacite = page(["capacity", "onboarding"], () => import("../pages/capacite/Capacite"));
const Journal = page(["journal", "onboarding"], () => import("../pages/journal/Journal"));
const Artifacts = page([], () => import("../pages/artifacts/Artifacts"));
const Prs = page("prs", () => import("../pages/prs/Prs"));
const DeliveryPage = page(["prs", "session"], () => import("../pages/delivery/Delivery"));
const ExtensionsPage = page("extensions", () => import("../pages/extensions/Extensions"));
const Reglages = page(["settings", "extensions", "goals"], () => import("../pages/reglages/Reglages"));
const Permissions = page("settings", () => import("../pages/reglages/Permissions"));
const Projets = page("settings", () => import("../pages/reglages/Projets"));
const Systeme = page(["system", "goals", "onboarding"], () => import("../pages/systeme/Systeme"));
const Nouvelle = page("newSession", () => import("../pages/nouvelle/Nouvelle"));
const Code = page("code", () => import("../pages/code/Code"));
const SetupPage = page("onboarding", () => import("../pages/setup/Setup"));
const FirstRun = page("onboarding", () => import("../pages/onboarding/FirstRun"));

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
  "/projets": "/projects",
  "/systeme": "/system",
  "/nouvelle": "/new",
  "/mise-en-place": "/setup",
  "/demarrer": "/start",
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
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && !typing(e.target)) {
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
    if (e.key === "?") {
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
            <Match when={path() === "/sessions" && param("filter") === "running"}>
              <Running />
            </Match>
            <Match when={path() === "/sessions"}>
              <Sessions />
            </Match>
            <Match when={path() === "/session"}>
              <SessionPage />
            </Match>
            <Match when={path() === "/autonomy"}>
              <Autonomie />
            </Match>
            <Match when={path() === "/work"}>
              <Travail />
            </Match>
            <Match when={path() === "/capacity"}>
              <Capacite />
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
            <Match when={path() === "/delivery"}>
              <DeliveryPage />
            </Match>
            <Match when={path() === "/extensions"}>
              <ExtensionsPage />
            </Match>
            <Match when={path() === "/settings"}>
              <Reglages />
            </Match>
            <Match when={path() === "/projects"}>
              <Projets />
            </Match>
            <Match when={path() === "/permissions"}>
              <Permissions />
            </Match>
            <Match when={path() === "/system"}>
              <Systeme />
            </Match>
            <Match when={path() === "/new"}>
              <Nouvelle />
            </Match>
            <Match when={path() === "/code"}>
              <Code />
            </Match>
            <Match when={path() === "/setup"}>
              <SetupPage />
            </Match>
            <Match when={path() === "/start"}>
              <FirstRun />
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

import { lazy, Show, Suspense } from "solid-js";
import { isEmpty, state } from "../../data";
import type { Bilan } from "../../gen/Bilan";
import { loadStrings, t } from "../../i18n";
import { getJson } from "../../net";
import { createResource } from "../../resource";
import { project } from "../../router";
import { backlogStamp } from "../backlog/backlog";
import { onPhone, onScreen, openDecision, reviewing } from "./openDecision";
import "./view.css";

const Drawer = lazy(() => import("./Drawer"));
const DecisionScreen = lazy(() => import("./DecisionScreen"));

/** A phone settles on the decision screen what the recommendation settles; the drawer keeps the rest. */
const screened = () => {
  const d = state.decisions.find((x) => x.id === openDecision());
  return reviewing() || (d !== undefined && onPhone() && onScreen(d));
};
const Home = lazy(() =>
  Promise.all([loadStrings(["composer", "backlog", "doing", "onboarding"]), import("./Home")]).then(
    ([, m]) => m,
  ),
);
const Welcome = lazy(() =>
  Promise.all([loadStrings(["onboarding", "composer"]), import("./Welcome")]).then(([, m]) => m),
);

/**
 * What the week line says: delivered since Monday, as the review of the week counts it. No milestone: its percent
 * read from a page of the backlog said 0 % of a milestone whose items were done.
 */
export interface Week {
  done: number;
}

/** `within` narrows the review to the project or group in view. */
async function loadWeek(scope: { within: string; v: number }): Promise<Week | null> {
  const within = scope.within ? `&p=${encodeURIComponent(scope.within)}` : "";
  const bilan = await getJson<Bilan>(`/api/bilan?period=week&fields=shipped${within}`).catch(() => null);
  return bilan ? { done: bilan.shipped } : null;
}

export default function View() {
  // Asked with the code of the home, not after it: the numbers arrive with the page.
  const [week] = createResource(() => ({ within: project(), v: backlogStamp() }), loadWeek, {
    initialValue: null,
  });
  return (
    <main class="page pg-view">
      <Show
        when={!isEmpty()}
        fallback={
          <Suspense>
            <Welcome />
          </Suspense>
        }
      >
        <div class="hm">
          <h1 class="hm-title">{t("home.title")}</h1>
          <Suspense fallback={<div class="cmp cmp-wait" aria-busy="true" />}>
            <Home week={week() ?? null} />
          </Suspense>
        </div>
        <Show when={openDecision() || reviewing()}>
          <Show when={screened()} fallback={<Drawer />}>
            <DecisionScreen />
          </Show>
        </Show>
      </Show>
    </main>
  );
}

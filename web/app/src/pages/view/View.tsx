import { lazy, Show, Suspense } from "solid-js";
import { isEmpty, state } from "../../data";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import { loadStrings, t } from "../../i18n";
import { createResource } from "../../resource";
import { inScope, scopedProject } from "../../shell/scope";
import { TipOfDay } from "../../ui/TipOfDay";
import { backlogStamp, loadColumn } from "../backlog/backlog";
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

const WEEK = 7 * 24 * 3600;

/** What the week line says: the items done over the last 7 days and the milestones of the projects in view. */
export interface Week {
  done: number;
  milestones: BacklogMilestone[];
}

/** The done column, newest first, read page after page until an item older than a week. */
async function loadWeek(scope: { p: string; v: number }): Promise<Week | null> {
  const since = Date.now() / 1000 - WEEK;
  const recent = (i: BacklogItem) => (i.done_at ?? 0) >= since;
  let done = 0;
  let cursor: string | null = null;
  let milestones: BacklogMilestone[] = [];
  do {
    const page = await loadColumn(scope.p, "done", cursor);
    if (!page || page === "error") return null;
    milestones = page.milestones;
    done += page.items.filter((i) => recent(i) && inScope(i.project)).length;
    cursor = page.items.length > 0 && page.items.every(recent) ? page.next_cursor : null;
  } while (cursor);
  return { done, milestones: milestones.filter((m) => inScope(m.project)) };
}

export default function View() {
  // Asked with the code of the home, not after it: the numbers arrive with the page.
  const [week] = createResource(() => ({ p: scopedProject(), v: backlogStamp() }), loadWeek, {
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
          <TipOfDay place="home" />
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

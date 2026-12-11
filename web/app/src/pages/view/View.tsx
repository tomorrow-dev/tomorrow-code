import { lazy, Show, Suspense } from "solid-js";
import { isEmpty, state } from "../../data";
import type { BacklogItem } from "../../gen/BacklogItem";
import type { BacklogMilestone } from "../../gen/BacklogMilestone";
import { loadStrings, t } from "../../i18n";
import { createResource } from "../../resource";
import { inScope, scopedProject } from "../../shell/scope";
import { TipOfDay } from "../../ui/TipOfDay";
import { backlogStamp, monday, readColumn } from "../backlog/backlog";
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

/** What the week line says: the items done since Monday and the milestones of the projects in view. */
export interface Week {
  done: number;
  milestones: BacklogMilestone[];
}

async function loadWeek(scope: { p: string; v: number }): Promise<Week | null> {
  const since = monday();
  const recent = (i: BacklogItem) => (i.done_at ?? 0) >= since;
  const page = await readColumn(scope.p, "done", recent);
  if (!page) return null;
  return {
    done: page.items.filter((i) => recent(i) && inScope(i.project)).length,
    milestones: page.milestones.filter((m) => inScope(m.project)),
  };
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

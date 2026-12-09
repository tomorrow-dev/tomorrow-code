import { createMemo, lazy, Show, Suspense } from "solid-js";
import { isEmpty, state } from "../../data";
import { projectName } from "../../format";
import { loadStrings, t } from "../../i18n";
import { Lazy } from "../../lazy";
import { navigate, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { Composer } from "./Composer";
import { onPhone, onScreen, openDecision, reviewing } from "./openDecision";
import { PeriodMenu } from "./PeriodMenu";
import { labels, summary } from "./period";
import "./view.css";

const Drawer = lazy(() => import("./Drawer"));
const DecisionScreen = lazy(() => import("./DecisionScreen"));

/** A phone settles on the decision screen what the recommendation settles; the drawer keeps the rest. */
const screened = () => {
  const d = state.decisions.find((x) => x.id === openDecision());
  return reviewing() || (d !== undefined && onPhone() && onScreen(d));
};
const Planned = lazy(() => import("../shared/Routines").then((m) => ({ default: m.Planned })));
const Home = lazy(() =>
  Promise.all([loadStrings(["composer", "backlog"]), import("./Home")]).then(([, m]) => m),
);
const Accounts = lazy(() => import("./Side").then((m) => ({ default: m.Accounts })));
const FirstRunCard = lazy(() =>
  Promise.all([loadStrings("onboarding"), import("../onboarding/FirstRunCard")]).then(([, m]) => m),
);
const Welcome = lazy(() => Promise.all([loadStrings("onboarding"), import("./Welcome")]).then(([, m]) => m));

export default function View() {
  const scoped = createMemo(() => state.projects.find((p) => p.id === project()));
  const sub = () => (summary() ? labels(summary() as NonNullable<ReturnType<typeof summary>>) : null);
  return (
    <main class="page pg-view">
      <header class="page-head">
        <div>
          <h1>{sub()?.title ?? t("per.today.title")}</h1>
          <p class="head-sub">
            <Show when={scoped()}>
              {(p) => (
                <span class="scope">
                  <span class={`pdot p${p().color}`} />
                  {projectName(p().id)}
                  <button type="button" title={t("ctx.all")} onClick={() => navigate("/", { project: "" })}>
                    <Icon name="x" />
                  </button>
                </span>
              )}
            </Show>
          </p>
        </div>
        <div class="actions">
          <PeriodMenu />
        </div>
      </header>
      <Show
        when={!isEmpty()}
        fallback={
          <Suspense>
            <Welcome />
          </Suspense>
        }
      >
        <Composer />
        <Suspense>
          <FirstRunCard />
        </Suspense>
        <div class="grid">
          <div>
            <Suspense>
              <Home />
            </Suspense>
          </div>
          <aside>
            <Planned />
            <Lazy height={0}>
              <Accounts />
            </Lazy>
          </aside>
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

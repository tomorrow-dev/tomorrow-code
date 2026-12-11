import { createMemo, lazy, Show, Suspense } from "solid-js";
import { isEmpty, state } from "../../data";
import { queue } from "../../decisions";
import { projectName } from "../../format";
import { loadStrings, t } from "../../i18n";
import { navigate, project } from "../../router";
import { Icon } from "../../shell/Icon";
import { onPhone, onScreen, openDecision, reviewing } from "./openDecision";
import { PeriodMenu } from "./PeriodMenu";
import { labels, period, summary } from "./period";
import "./view.css";

const Drawer = lazy(() => import("./Drawer"));
const DecisionScreen = lazy(() => import("./DecisionScreen"));

/** A phone settles on the decision screen what the recommendation settles; the drawer keeps the rest. */
const screened = () => {
  const d = state.decisions.find((x) => x.id === openDecision());
  return reviewing() || (d !== undefined && onPhone() && onScreen(d));
};
const Home = lazy(() =>
  Promise.all([loadStrings(["composer", "backlog", "doing"]), import("./Home")]).then(([, m]) => m),
);
const FirstRunCard = lazy(() =>
  Promise.all([loadStrings("onboarding"), import("../onboarding/FirstRunCard")]).then(([, m]) => m),
);
// The head of the page (greeting, « nothing waits ») reads the strings of the home: loaded here too.
const Welcome = lazy(() =>
  Promise.all([loadStrings(["onboarding", "composer"]), import("./Welcome")]).then(([, m]) => m),
);

const greeting = () => {
  const h = new Date().getHours();
  return t(h < 12 ? "home.hi_am" : h < 18 ? "home.hi_pm" : "home.hi_eve");
};

/** « 4 things need you today. About 4 min. »: what waits and how long it takes, never a count of internals. */
const need = (): string => {
  const n = queue().length;
  if (n === 0) return t("home.calm");
  const min = Math.max(1, Math.round(queue().reduce((s, d) => s + d.estimate_secs, 0) / 60));
  return t(n === 1 ? "home.need_one" : "home.need", { n, min });
};

export default function View() {
  const scoped = createMemo(() => state.projects.find((p) => p.id === project()));
  const sub = () => (summary() ? labels(summary() as NonNullable<ReturnType<typeof summary>>) : null);
  return (
    <main class="page pg-view">
      <header class="page-head">
        <div>
          <h1>{period() === "today" ? greeting() : (sub()?.title ?? greeting())}</h1>
          <p class="head-sub">
            <Show when={period() === "today"}>{need()} </Show>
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
        <Suspense>
          <FirstRunCard />
        </Suspense>
        <div class="grid">
          <div>
            <Suspense>
              <Home />
            </Suspense>
          </div>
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

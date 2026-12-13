import { For, Show } from "solid-js";
import { refusalQuiet, send, state } from "../../data";
import { age, fullDate, projectName } from "../../format";
import type { PrState } from "../../gen/PrState";
import type { PullRequest } from "../../gen/PullRequest";
import type { PullRequests } from "../../gen/PullRequests";
import type { Key } from "../../i18n";
import { locale, t } from "../../i18n";
import { createResource } from "../../resource";
import { href, navigate, param, project } from "../../router";
import { Icon, Logo } from "../../shell/Icon";
import { inScope, scopedProject } from "../../shell/scope";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Empty } from "../../ui/Empty";
import { ErrorCard } from "../../ui/ErrorCard";
import { PageHeader } from "../../ui/PageHeader";
import { Panel } from "../../ui/Panel";
import { Row } from "../../ui/Row";
import { DeliveryView } from "../delivery/Delivery";
import "./prs.css";
import { getJson } from "../../net";

const GROUPS: { state: PrState; label: Key; hint: Key }[] = [
  { state: "ready", label: "prs.g.ready", hint: "prs.g.ready_hint" },
  { state: "review", label: "prs.g.review", hint: "prs.g.review_hint" },
  { state: "blocked", label: "prs.g.blocked", hint: "prs.g.blocked_hint" },
  { state: "draft", label: "prs.g.draft", hint: "prs.g.draft_hint" },
];
const CLASS: Record<PrState, string> = {
  ready: "ready",
  review: "review",
  blocked: "red",
  draft: "draft",
};
const number = (n: number) => new Intl.NumberFormat(locale()).format(n);
const CHECK: Record<string, string> = {
  ok: "ok",
  bad: "bad",
  running: "run",
  todo: "",
};

const load = (scope: { p: string }): Promise<PullRequests> =>
  getJson(`/api/prs${scope.p ? `?p=${encodeURIComponent(scope.p)}` : ""}`);

/** Changes one parameter of the address, without a new entry in the history. */
function setParam(name: string, value: string | null): void {
  const u = new URL(location.href);
  if (value) u.searchParams.set(name, value);
  else u.searchParams.delete(name);
  navigate(u.pathname + u.search, { replace: true });
}

const merge = (n: number) => {
  void send({ cmd: "merge_pr", number: n });
  toast(t("prs.merged", { n }), { undo: () => toast(t("prs.merge_undone")) });
};
const retry = (n: number) => {
  void send({ cmd: "retry_pr", number: n });
  toast(t("prs.retry_done", { n }));
};

/** What can be done on a pull request (ADR 0024): open it, then merge or retry it as its state allows. */
const actionsOf = defineActions("pr", (pr: PullRequest): Act[] => {
  const out: Act[] = [
    {
      id: "open",
      label: t("prs.a.open"),
      run: () => setParam("pr", String(pr.number)),
      keys: "Enter",
    },
  ];
  if (pr.state === "ready")
    out.push({
      id: "merge",
      label: t("prs.merge"),
      run: () => merge(pr.number),
    });
  if (pr.state === "blocked")
    out.push({
      id: "retry",
      label: t("prs.retry"),
      run: () => retry(pr.number),
    });
  const page = `/session?s=${pr.session}`;
  out.push({
    id: "session",
    label: t("prs.session"),
    run: () => navigate(page),
    href: href(page),
  });
  out.push({
    id: "copy",
    label: t("prs.a.copy"),
    run: () => void navigator.clipboard?.writeText(`#${pr.number}`).then(() => toast(t("prs.a.copied"))),
  });
  return out;
});

function Line(props: {
  pr: PullRequest;
  menu: ReturnType<ReturnType<typeof useActionMenu<PullRequest>>["on"]>;
  onMore: (el: HTMLElement) => void;
}) {
  const pr = () => props.pr;
  const pj = () => state.projects.find((p) => p.id === pr().project);
  const open = () => setParam("pr", String(pr().number));
  return (
    <div {...props.menu}>
      <Row
        title={pr().title}
        status={<Icon name={pr().state === "blocked" ? "x" : "pr"} />}
        onOpen={open}
        onMore={props.onMore}
        selected={param("pr") === String(pr().number)}
        project={
          project() ? undefined : (
            <>
              <span class={`pdot p${pj()?.color ?? 0}`} />
              {projectName(pr().project)}
            </>
          )
        }
        meta={<span title={fullDate(pr().created_at)}>{age(pr().created_at) || t("drawer.now")}</span>}
        actions={
          <>
            <Show when={pr().state === "ready"}>
              <button class="btn sm primary" type="button" onClick={() => merge(pr().number)}>
                {t("prs.merge")}
              </button>
            </Show>
            <Show when={pr().state === "blocked"}>
              <button class="btn sm" type="button" onClick={() => retry(pr().number)}>
                {t("prs.retry")}
              </button>
            </Show>
            <Show when={pr().state === "draft"}>
              <a class="btn sm ghost" href={href(`/session?s=${pr().session}`)}>
                {t("prs.session")}
              </a>
            </Show>
          </>
        }
      >
        <span class="mono num">#{pr().number}</span>
        <span class="checks">
          <For each={pr().checks}>
            {(c) => <span class={`ck ${CHECK[c.state]}`} title={c.label} role="img" aria-label={c.label} />}
          </For>
        </span>
        <span class="delta">
          <span class="sig-ok">+{number(pr().added)}</span>{" "}
          <span class="sig-bad">−{number(pr().removed)}</span>
        </span>
      </Row>
    </div>
  );
}

export default function Prs() {
  const menu = useActionMenu<PullRequest>(actionsOf);
  const [data, { refetch }] = createResource(() => ({ p: scopedProject() }), load);
  const items = () => (data()?.items ?? []).filter((p) => inScope(p.project));
  const scoped = () => state.projects.find((p) => p.id === project());
  /** The one thing a project without GitHub needs here: a private repository of its own. */
  const linkGithub = () => {
    const id = scoped()?.id;
    if (!id) return;
    void refusalQuiet({ cmd: "git_publish", project: id }).then((refused) =>
      toast(refused ? t("prs.link_failed") : t("prs.linked"), { error: !!refused }),
    );
  };
  const granted = () => (data()?.auto_merge ?? []).filter((a) => inScope(a.project));
  const opened = () => items().find((p) => String(p.number) === param("pr"));
  return (
    <main class="page ui-page pg-prs">
      <PageHeader
        title={t("nav.prs")}
        count={items().length}
        action={
          <Show when={scoped()?.github}>
            <a class="btn sm ghost" href="#">
              <Logo name="github" />
              {t("prs.open_github")}
            </a>
          </Show>
        }
      />
      <div class="ui-scroll">
        <Show when={granted()[0]}>
          {(a) => (
            <div class="auto">
              <Icon name="check" />
              <span>
                <b>{t("prs.auto_title")}</b> {t("prs.auto_text", { project: projectName(a().project) })}
              </span>
              <a class="btn sm ghost" href={href("/settings")}>
                {t("prs.tune")}
              </a>
            </div>
          )}
        </Show>
        <For each={GROUPS}>
          {(g) => {
            const xs = () => items().filter((p) => p.state === g.state);
            return (
              <Show when={xs().length > 0}>
                <div class={`ui-group ${CLASS[g.state]}`}>
                  <b>{t(g.label)}</b>
                  <span class="num">{xs().length}</span>
                  <span>{t(g.hint)}</span>
                </div>
                <div class={CLASS[g.state]}>
                  <For each={xs()}>
                    {(p) => <Line pr={p} menu={menu.on(p)} onMore={(el) => menu.openAt(p, el)} />}
                  </For>
                </div>
              </Show>
            );
          }}
        </For>
        <Show when={data.error}>
          <ErrorCard what={t("prs.what")} retry={() => void refetch()} />
        </Show>
        <Show when={items().length === 0 && !data.loading && !data.error}>
          <Empty
            icon="pr"
            text={scoped() && !scoped()?.github ? t("prs.none_local") : t("prs.none_hint")}
            action={
              scoped() && !scoped()?.github
                ? { label: t("prs.link_github"), run: linkGithub }
                : { label: t("nav.new_session"), run: () => navigate("/new") }
            }
          />
        </Show>
      </div>
      <Panel
        open={!!param("pr")}
        onClose={() => setParam("pr", null)}
        title={opened()?.title ?? `#${param("pr")}`}
        status={<Icon name="pr" />}
        id={param("pr") ? `#${param("pr")}` : undefined}
        onExpand={() => navigate(`/delivery?pr=${param("pr")}`)}
      >
        <Show when={param("pr")} keyed>
          {(n) => <DeliveryView pr={n} />}
        </Show>
      </Panel>
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={actionsOf(m().of)} close={menu.close} />}
      </Show>
    </main>
  );
}

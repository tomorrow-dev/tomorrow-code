import { createMemo, createSignal, For, Show } from "solid-js";
import { age, fullDate } from "../../format";
import { t } from "../../i18n";
import { http } from "../../net";
import { createResource } from "../../resource";
import { navigate } from "../../router";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { type Act, ActionMenu, useActionMenu } from "../../ui/ActionMenu";
import { defineActions } from "../../ui/actions";
import { Empty } from "../../ui/Empty";
import { PageHeader } from "../../ui/PageHeader";
import { Row } from "../../ui/Row";

interface Artifact {
  id: string;
  link: string;
  version: number;
  title: string;
  kind: string;
  at_ms: number;
}

async function load(): Promise<Artifact[]> {
  const res = await http("/api/artifacts");
  return res.ok ? ((await res.json()) as Artifact[]) : [];
}

const PINS = "tmrw.artifacts.pinned";

function loadPins(): string[] {
  try {
    return JSON.parse(localStorage.getItem(PINS) ?? "[]") as string[];
  } catch {
    return [];
  }
}

export default function Artifacts() {
  const [raw] = createResource(load);
  const [pins, setPins] = createSignal(loadPins());
  const rows = createMemo(() => {
    const p = pins();
    const all = raw() ?? [];
    return [...all.filter((r) => p.includes(r.id)), ...all.filter((r) => !p.includes(r.id))];
  });
  const toggle = (id: string) => {
    const next = pins().includes(id) ? pins().filter((x) => x !== id) : [...pins(), id];
    setPins(next);
    try {
      localStorage.setItem(PINS, JSON.stringify(next));
    } catch {
      /* storage blocked: the pin lasts until the page closes */
    }
  };
  /** The actions of an artifact (ADR 0024): open it, copy its link, pin it. */
  const artifactActs = defineActions("artifact", (row: Artifact): Act[] => [
    {
      id: "open",
      label: t("artifacts.open"),
      icon: "right",
      keys: "Enter",
      run: () => void window.open(row.link, "_blank", "noopener"),
    },
    {
      id: "copy",
      label: t("artifacts.copy_link"),
      icon: "clip",
      run: () => void navigator.clipboard?.writeText(row.link).then(() => toast(t("act.copied"))),
    },
    {
      id: "pin",
      label: pins().includes(row.id) ? t("artifacts.unpin") : t("artifacts.pin"),
      icon: "check",
      run: () => toggle(row.id),
    },
  ]);
  const menu = useActionMenu<Artifact>(artifactActs);
  return (
    <main class="page ui-page pg-artifacts">
      <Show when={menu.menu()}>
        {(m) => <ActionMenu at={m()} acts={artifactActs(m().of)} close={menu.close} />}
      </Show>
      <PageHeader title={t("nav.artifacts")} count={rows().length || undefined} />
      <div class="ui-scroll">
        <Show
          when={rows().length > 0}
          fallback={
            <Show when={!raw.loading}>
              <Empty
                icon="file"
                text={t("artifacts.empty")}
                action={{ label: t("nav.new_session"), run: () => navigate("/new") }}
              />
            </Show>
          }
        >
          <For each={rows()}>
            {(row) => (
              <Row
                title={row.title}
                status={<Icon name="file" />}
                project={`${row.kind} · v${row.version}`}
                onOpen={() => window.open(row.link, "_blank", "noopener")}
                menu={menu.on(row)}
                onMore={(el) => menu.openAt(row, el)}
                meta={
                  <span title={fullDate(Math.floor(row.at_ms / 1000))}>
                    {age(Math.floor(row.at_ms / 1000)) || t("drawer.now")}
                  </span>
                }
                actions={
                  <button
                    class="btn sm ghost"
                    type="button"
                    aria-pressed={pins().includes(row.id)}
                    onClick={() => toggle(row.id)}
                  >
                    {pins().includes(row.id) ? t("artifacts.unpin") : t("artifacts.pin")}
                  </button>
                }
              >
                <Show when={pins().includes(row.id)}>
                  <span class="tag">{t("artifacts.pinned")}</span>
                </Show>
              </Row>
            )}
          </For>
        </Show>
      </div>
    </main>
  );
}

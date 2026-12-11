import { createResource, For, Show } from "solid-js";
import { projectName } from "../../format";
import type { Session } from "../../gen/Session";
import type { SessionDetail } from "../../gen/SessionDetail";
import type { Key } from "../../i18n";
import { t } from "../../i18n";
import { http } from "../../net";
import { Skeleton } from "../../ui/Skeleton";
import { spent, subscribed } from "../session/Foot";
import { ShowMe } from "../session/ShowMe";
import { undoAll } from "../session/undoAll";

/** Files listed before « and N more ». */
const FILES = 12;

async function loadDetail(id: string): Promise<SessionDetail | null> {
  const res = await http(`/api/session?id=${encodeURIComponent(id)}`, undefined, { expect: [404] });
  return res.ok ? ((await res.json()) as SessionDetail) : null;
}

/** What was said last: the agent's last text, else the person's last message, its marks dropped. */
function lastMessage(d: SessionDetail): string {
  for (const turn of [...d.turns].reverse()) {
    const text = [...turn.blocks].reverse().find((b) => b.block === "text");
    if (text && text.block === "text" && text.text.trim()) return text.text;
    if (turn.user.text.trim()) return turn.user.text;
  }
  return "";
}

const plain = (text: string) => text.replace(/\*\*|`/g, "").trim();

/** The preview of a session in the panel: where it stands, what it said last, what it changed, what it cost. */
export function Preview(props: { s: Session }) {
  const [detail, { mutate }] = createResource(() => props.s.id, loadDetail);
  // "Undo all" empties the list at once, "Redo" puts it back.
  let undone: SessionDetail["files"] = [];
  const changed = (back: boolean) =>
    mutate((d) => {
      if (!d) return d;
      if (back) undone = d.files;
      return { ...d, files: back ? [] : undone };
    });
  const branch = () => props.s.branch || detail()?.head.branch || "";
  const cost = () => {
    const d = detail();
    return d ? spent(d.head.cost, subscribed(d.head, d.quota)) : null;
  };
  return (
    <>
      <dl class="ses-facts">
        <dt>{t("sessions.p.state")}</dt>
        <dd>{t(`sessions.s.${props.s.state}` as Key)}</dd>
        <dt>{t("sessions.p.project")}</dt>
        <dd>{projectName(props.s.project)}</dd>
        <Show when={branch()}>
          <dt>{t("sessions.p.branch")}</dt>
          <dd class="mono">{branch()}</dd>
        </Show>
        <Show when={cost()}>
          {(cost) => (
            <>
              <dt>{t("sessions.p.cost")}</dt>
              <dd>{cost()}</dd>
            </>
          )}
        </Show>
      </dl>
      <Show
        when={!detail.loading}
        fallback={
          <div class="ses-wait">
            <Skeleton width="40%" />
            <Skeleton />
            <Skeleton width="80%" />
          </div>
        }
      >
        <Show when={detail()} fallback={<p class="muted">{t("sessions.p.none")}</p>}>
          {(d) => (
            <>
              <div>
                <ShowMe id={props.s.id} tasks={d().tasks} />
              </div>
              <Show when={lastMessage(d())}>
                {(text) => (
                  <section class="ses-sec">
                    <h3>{t("sessions.p.last")}</h3>
                    <p class="ses-last">{plain(text())}</p>
                  </section>
                )}
              </Show>
              <section class="ses-sec">
                <h3>{t("sessions.p.files", { n: d().files.length })}</h3>
                <Show when={d().files.length > 0} fallback={<p class="muted">{t("sessions.p.no_files")}</p>}>
                  <ul class="ses-files">
                    <For each={d().files.slice(0, FILES)}>
                      {(f) => (
                        <li>
                          <span class="mono">{f.path}</span>
                          <span class="plus">+{f.added}</span>
                          <span class="minus">−{f.removed}</span>
                        </li>
                      )}
                    </For>
                  </ul>
                  <Show when={d().files.length > FILES}>
                    <p class="muted">{t("sessions.p.more_files", { n: d().files.length - FILES })}</p>
                  </Show>
                  <div>
                    <button
                      class="btn sm"
                      type="button"
                      title={t("sessions.p.undo_all_title")}
                      onClick={() => void undoAll(props.s.id, changed)}
                    >
                      {t("sessions.p.undo_all")}
                    </button>
                  </div>
                </Show>
              </section>
            </>
          )}
        </Show>
      </Show>
    </>
  );
}

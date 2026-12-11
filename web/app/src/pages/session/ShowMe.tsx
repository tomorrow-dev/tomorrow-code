import { createEffect, createResource, onCleanup, Show } from "solid-js";
import type { BackgroundTask } from "../../gen/BackgroundTask";
import { t } from "../../i18n";
import { http } from "../../net";
import { Icon } from "../../shell/Icon";

/** How long before asking again while a command runs and no app answers yet: a dev server takes a moment. */
const AGAIN_MS = 5000;

async function appUrl(id: string): Promise<string | null> {
  const res = await http(`/api/session/app?id=${encodeURIComponent(id)}`, undefined, {
    expect: [204, 404],
    background: true,
  });
  if (res.status !== 200) return null;
  return ((await res.json()) as { url: string }).url;
}

const LOOPBACK = /^(localhost|127\.0\.0\.1|\[::1\])$/;

/** The app's address from this browser: on another device, `localhost` is the machine of the daemon. */
function reachable(url: string): string {
  if (LOOPBACK.test(location.hostname)) return url;
  const u = new URL(url);
  u.hostname = location.hostname;
  return u.toString();
}

/** "Show me": opens the app the session runs in a new tab, when one answers. */
export function ShowMe(props: { id: string; tasks: BackgroundTask[] }) {
  const running = () => props.tasks.filter((x) => x.kind === "command" && x.ended_at === null).length;
  const [url, { refetch }] = createResource(
    () => `${props.id}:${running()}`,
    () => appUrl(props.id),
  );
  createEffect(() => {
    if (url.loading || url() || running() === 0) return;
    const timer = setTimeout(() => void refetch(), AGAIN_MS);
    onCleanup(() => clearTimeout(timer));
  });
  return (
    <Show when={url()}>
      {(u) => (
        <a
          class="btn sm"
          href={reachable(u())}
          target="_blank"
          rel="noopener"
          title={t("showme.title", { url: reachable(u()) })}
        >
          <Icon name="play" />
          <span class="txt-sm">{t("showme.btn")}</span>
        </a>
      )}
    </Show>
  );
}

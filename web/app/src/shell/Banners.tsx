import { createSignal, Show } from "solid-js";
import { etat, loadState, online, send, start } from "../data";
import type { SystemReport } from "../gen/SystemReport";
import { t } from "../i18n";
import { daemonStarting, http } from "../net";
import { createResource } from "../resource";
import { toast } from "../ui";
import { Icon } from "./Icon";
import { refetchRegistry, registry } from "./scope";

function withoutEtat(): string {
  const u = new URL(location.href);
  u.searchParams.delete("etat");
  return u.pathname + u.search;
}

const NO_OFFER = "tmrw.no_service_offer";

/** The offer to install the service of a daemon started by hand, until it is answered (U7). */
function ServiceOffer() {
  const [report] = createResource(async () => {
    if (sessionStorage.getItem(NO_OFFER)) return null;
    const res = await http("/api/system", undefined, { background: true }).catch(() => null);
    const read = res?.ok ? ((await res.json()) as SystemReport) : null;
    if (read && !read.service_offer) sessionStorage.setItem(NO_OFFER, "1");
    return read;
  });
  const [answered, setAnswered] = createSignal(false);
  const answer = (install: boolean) => {
    setAnswered(true);
    void send({ cmd: "answer_service_offer", install });
    if (install) toast(t("service.installing"));
  };
  return (
    <Show when={report()?.service_offer && !answered()}>
      <div class="banner soft" role="status">
        <Icon name="server" />
        <span>
          <b>{t("service.title")}</b> <span class="muted">{t("service.detail")}</span>
        </span>
        <span style="margin-left:auto" />
        <button class="btn sm" type="button" onClick={() => answer(true)}>
          {t("service.install")}
        </button>
        <button class="btn sm ghost" type="button" onClick={() => answer(false)}>
          {t("service.decline")}
        </button>
      </div>
    </Show>
  );
}

export function Banners() {
  return (
    <>
      <ServiceOffer />
      <Show when={daemonStarting()}>
        <div class="banner soft" role="status">
          <Icon name="server" />
          <span>{t("state.starting")}</span>
        </div>
      </Show>
      <Show when={registry.error}>
        <div class="banner err" role="alert">
          <Icon name="alert" />
          <span>{t("state.registry_error")}</span>
          <span style="margin-left:auto" />
          <button class="btn sm" type="button" onClick={refetchRegistry}>
            {t("state.retry")}
          </button>
        </div>
      </Show>
      <Show when={loadState() === "error"}>
        <div class="banner err" role="alert">
          <Icon name="alert" />
          <span>{t("state.error")}</span>
          <span style="margin-left:auto" />
          <button class="btn sm" type="button" onClick={() => void start()}>
            {t("state.retry")}
          </button>
        </div>
      </Show>
      <Show when={loadState() === "ready" && !online()}>
        <div class="banner" role="status">
          <Icon name="wifioff" />
          <span>{t("state.offline")}</span>
          <span style="margin-left:auto" />
          <button class="btn sm" type="button" onClick={() => void start()}>
            {t("state.retry")}
          </button>
        </div>
      </Show>
      <Show when={etat()}>
        <a class="etat-pill" href={withoutEtat()}>
          {t("state.simulated", { state: etat() ?? "" })} <Icon name="x" />
        </a>
      </Show>
    </>
  );
}

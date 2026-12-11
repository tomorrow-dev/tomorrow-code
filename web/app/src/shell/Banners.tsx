import { createSignal, Show } from "solid-js";
import { loadState, online, send, simulated, start, state } from "../data";
import { t } from "../i18n";
import { daemonStarting } from "../net";
import { toast } from "../ui";
import { Icon } from "./Icon";
import { refetchRegistry, registry } from "./scope";

function withoutSimulated(): string {
  const u = new URL(location.href);
  u.searchParams.delete("state");
  return u.pathname + u.search;
}

/** The offer to install the service of a daemon started by hand, until it is answered (U7). */
function ServiceOffer() {
  const [answered, setAnswered] = createSignal(false);
  const answer = (install: boolean) => {
    setAnswered(true);
    void send({ cmd: "answer_service_offer", install });
    if (install) toast(t("service.installing"));
  };
  return (
    <Show when={state.offer && !answered()}>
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
      <Show when={simulated()}>
        <a class="state-pill" href={withoutSimulated()}>
          {t("state.simulated", { state: simulated() ?? "" })} <Icon name="x" />
        </a>
      </Show>
    </>
  );
}

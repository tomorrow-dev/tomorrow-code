import { For, Show } from "solid-js";
import { send, state } from "../../data";
import type { Account } from "../../gen/Account";
import { locale, t } from "../../i18n";
import { href } from "../../router";
import { Icon, ProviderLogo } from "../../shell/Icon";
import { toast } from "../../ui";

const HOT = 85;
/** Below this share of a quota the accounts stay on the Capacity page. */
const SHOWN = 75;

function figures(a: Account): { v: number; label: string } {
  const u = a.usage;
  if (u.kind === "subscription") return { v: u.window_5h, label: `${u.window_5h} % · 5 h` };
  if (u.kind === "api") {
    const spent = new Intl.NumberFormat(locale(), {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    }).format(u.spent_cents / 100);
    return {
      v: (u.spent_cents / Math.max(u.budget_cents, 1)) * 100,
      label: `${spent} / ${u.budget_cents / 100} $`,
    };
  }
  return { v: (u.used / Math.max(u.limit, 1)) * 100, label: `${u.used} / ${u.limit} req.` };
}

export function Accounts() {
  const on = () => state.settings.auto_switch;
  return (
    <Show when={state.accounts.some((a) => figures(a).v >= SHOWN)}>
      <section class="sec" aria-labelledby="h-c">
        <div class="sec-h">
          <h2 id="h-c">{t("accounts.title")}</h2>
          <a class="r" href={href("/capacite")}>
            {t("nav.capacity")}
          </a>
        </div>
        <div class="box">
          <For each={state.accounts}>
            {(a) => {
              const f = () => figures(a);
              return (
                <div class="acc">
                  <ProviderLogo provider={a.provider} />
                  <span>
                    <b>{a.name}</b> <small>{a.plan}</small>
                  </span>
                  <span class="num" classList={{ warn: f().v >= HOT }}>
                    {f().label}
                  </span>
                  <span class="bar" classList={{ hot: f().v >= HOT }}>
                    <i style={{ width: `${f().v}%` }} />
                  </span>
                </div>
              );
            }}
          </For>
          <div class="router">
            <Icon name="zap" />
            <span>{t("accounts.auto_switch")}</span>
            <button
              class="sw-btn"
              type="button"
              aria-pressed={on()}
              onClick={() => {
                const next = !on();
                void send({ cmd: "set_auto_switch", enabled: next });
                toast(next ? t("accounts.switch_on") : t("accounts.switch_off"));
              }}
            >
              <span class="sw" />
              <span>{on() ? t("accounts.active") : t("accounts.cut")}</span>
            </button>
          </div>
        </div>
      </section>
    </Show>
  );
}

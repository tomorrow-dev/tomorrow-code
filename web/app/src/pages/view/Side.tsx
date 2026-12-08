import { For, Show } from "solid-js";
import { state } from "../../data";
import type { Account } from "../../gen/Account";
import { locale, t } from "../../i18n";
import { href } from "../../router";
import { ProviderLogo } from "../../shell/Icon";
import { QuotaBars, type QuotaLine, quotaAlert, subscriptionLines } from "../shared/QuotaBars";

const HOT = 85;
/** Below this share of a budget or a daily limit the accounts stay on the Capacity page. */
const SHOWN = 70;

function figures(a: Account): { v: number; label: string } | null {
  const u = a.usage;
  if (u.kind === "subscription") return null;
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

const windows = (a: Account): QuotaLine[] =>
  a.usage.kind === "subscription" ? subscriptionLines(a.usage, "5h", "7d") : [];

/** Whether an account needs to be seen: a window past 70 % or ahead of its pace, a budget past 70 %. */
const alerting = (a: Account) => windows(a).some((q) => quotaAlert(q)) || (figures(a)?.v ?? 0) >= SHOWN;

/** The accounts that need to be seen; the others and the auto switch stay on the Capacity page. */
export function Accounts() {
  const shown = () => state.accounts.filter(alerting);
  return (
    <Show when={shown().length > 0}>
      <section class="sec" aria-labelledby="h-c">
        <div class="sec-h">
          <h2 id="h-c">{t("accounts.title")}</h2>
          <a class="r" href={href("/capacite")}>
            {t("nav.capacity")}
          </a>
        </div>
        <div class="box">
          <For each={shown()}>
            {(a) => (
              <div class="acc">
                <ProviderLogo provider={a.provider} />
                <span>
                  <b>{a.name}</b> <small>{a.plan}</small>
                </span>
                <Show
                  when={figures(a)}
                  fallback={
                    <span class="qrow">
                      <QuotaBars lines={windows(a)} alerts />
                    </span>
                  }
                >
                  {(f) => (
                    <>
                      <span class="num" classList={{ warn: f().v >= HOT }}>
                        {f().label}
                      </span>
                      <span class="bar" classList={{ hot: f().v >= HOT }}>
                        <i style={{ width: `${f().v}%` }} />
                      </span>
                    </>
                  )}
                </Show>
              </div>
            )}
          </For>
        </div>
      </section>
    </Show>
  );
}

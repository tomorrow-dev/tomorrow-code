import type { Account } from "../gen/Account";
import { t } from "../i18n";
import { href, navigate } from "../router";
import { toast } from "../ui";
import type { Act } from "./ActionMenu";
import { defineActions } from "./actions";

/** The actions of an account (ADR 0024), in the rail and on the capacity page: its usage, its settings, its name. */
export const accountActs = defineActions("account", (a: Account): Act[] => [
  {
    id: "capacity",
    label: t("acc.capacity"),
    icon: "gauge",
    run: () => navigate("/capacity"),
    href: href("/capacity"),
  },
  {
    id: "settings",
    label: t("acc.settings"),
    icon: "settings",
    run: () => navigate("/settings/accounts"),
    href: href("/settings/accounts"),
  },
  {
    id: "copy",
    label: t("acc.copy"),
    icon: "clip",
    run: () => void navigator.clipboard?.writeText(a.name).then(() => toast(t("act.copied"))),
  },
]);

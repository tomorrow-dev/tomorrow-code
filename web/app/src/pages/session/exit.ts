import type { SessionDetail } from "../../gen/SessionDetail";
import { t } from "../../i18n";
import { navigate } from "../../router";
import { toast } from "../../ui";
import { spent, subscribed } from "./Foot";

/** `/exit`, "Terminer la session": leaves the page with the recap of the turns and the cost. */
export function exitSession(d: SessionDetail) {
  const cost = spent(d.head.cost, subscribed(d.head, d.quota));
  toast(
    [d.head.title, t("session.exit_turns", { n: d.turns.length }), cost && `${t("session.cost")} ${cost}`]
      .filter(Boolean)
      .join(" · "),
    {
      ms: 6000,
    },
  );
  navigate("/");
}

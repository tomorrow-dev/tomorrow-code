import { act } from "../../activity/store";
import { refusalAll } from "../../data";
import type { BacklogItem } from "../../gen/BacklogItem";
import { t } from "../../i18n";
import { bumpBacklog } from "./backlog";

/** Folds the duplicate `from` into `into`; the activity line brings the duplicate back. */
export async function merge(from: BacklogItem, into: BacklogItem): Promise<void> {
  await act({
    label: t("triage.merged", { from: from.title, into: into.title }),
    target: `item:${from.id}`,
    run: async () => {
      const reason = await refusalAll([{ cmd: "backlog_merge", from: from.id, into: into.id }]);
      bumpBacklog();
      return reason;
    },
    undo: async () => {
      await refusalAll([{ cmd: "backlog_restore", project: from.project, id: from.id }]);
      bumpBacklog();
    },
  });
}

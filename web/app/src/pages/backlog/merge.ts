import { send } from "../../data";
import type { BacklogItem } from "../../gen/BacklogItem";
import { t } from "../../i18n";
import { toast } from "../../ui";
import { bumpBacklog } from "./backlog";

/** Folds the duplicate `from` into `into`; the toast brings the duplicate back. */
export async function merge(from: BacklogItem, into: BacklogItem): Promise<void> {
  if (!(await send({ cmd: "backlog_merge", from: from.id, into: into.id }))) return;
  bumpBacklog();
  toast(t("triage.merged", { from: from.title, into: into.title }), {
    undo: () => {
      void (async () => {
        await send({ cmd: "backlog_restore", project: from.project, id: from.id });
        bumpBacklog();
        toast(t("kb.undone"));
      })();
    },
  });
}

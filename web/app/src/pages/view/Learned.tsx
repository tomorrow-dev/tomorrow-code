import { For, Show } from "solid-js";
import { act } from "../../activity/store";
import { refusalAll } from "../../data";
import type { ProposedSkill } from "../../gen/ProposedSkill";
import { t } from "../../i18n";
import { bumpBacklog } from "../backlog/backlog";

const decide = async (skill: ProposedSkill, keep: boolean) => {
  await act({
    label: t(keep ? "home.learned_kept" : "home.learned_dropped", { name: skill.name }),
    target: `skill:${skill.name}`,
    run: () =>
      refusalAll([{ cmd: keep ? "keep_skill" : "discard_skill", project: skill.project, name: skill.name }]),
  });
  bumpBacklog();
};

/** « Ce que l'agent a appris »: the skills proposed at the end of an item, each with its origin and its two answers. */
export default function Learned(props: { skills: ProposedSkill[] }) {
  return (
    <Show when={props.skills.length > 0}>
      <section class="hm-learned" aria-label={t("home.learned")}>
        <h3 class="hm-learned-h">{t("home.learned")}</h3>
        <For each={props.skills}>
          {(skill) => (
            <div class="wk-skill">
              <span class="wk-skill-t">
                <b>{skill.name}</b>
                <span class="muted">
                  {skill.description}
                  <Show when={skill.origin_title}>
                    {(title) => ` · ${t("home.learned_from", { title: title() })}`}
                  </Show>
                </span>
              </span>
              <button class="btn sm primary" type="button" onClick={() => void decide(skill, true)}>
                {t("home.learned_keep")}
              </button>
              <button class="btn sm ghost" type="button" onClick={() => void decide(skill, false)}>
                {t("home.learned_drop")}
              </button>
            </div>
          )}
        </For>
      </section>
    </Show>
  );
}

import { createSignal, onCleanup, onMount, Show } from "solid-js";
import type { SkillText } from "../../gen/SkillText";
import { t } from "../../i18n";
import { http } from "../../net";
import { createResource } from "../../resource";
import { Icon } from "../../shell/Icon";
import { toast } from "../../ui";
import { Markdown } from "../session/Markdown";
import { run, split } from "./skills";

const TEMPLATE = "---\nname: {name}\ndescription: {description}\n---\n\n";

async function load(q: { name: string; project: string }): Promise<SkillText | null> {
  const res = await http(`/api/skill?p=${encodeURIComponent(q.project)}&name=${encodeURIComponent(q.name)}`);
  return res.ok ? ((await res.json()) as SkillText) : null;
}

/** The `SKILL.md` of a skill, written on the left and shown on the right; `name` null makes a new one. */
export default function SkillEditor(props: {
  name: string | null;
  project: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [skill] = createResource(
    () => (props.name ? { name: props.name, project: props.project } : null),
    load,
  );
  const [name, setName] = createSignal("");
  const [user, setUser] = createSignal(!props.project);
  const [text, setText] = createSignal<string | null>(null);
  const current = () =>
    text() ??
    skill()?.text ??
    (props.name
      ? ""
      : TEMPLATE.replace("{name}", name() || "my-skill").replace("{description}", t("ext.skill_desc_ph")));
  const editable = () => !props.name || (skill()?.editable ?? false);
  const parts = () => split(current());
  const keys = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
  onMount(() => document.addEventListener("keydown", keys));
  onCleanup(() => document.removeEventListener("keydown", keys));

  const save = async () => {
    const skillName = props.name ?? name().trim();
    if (!skillName) return toast(t("ext.skill_name_missing"));
    const scope = props.name ? skill()?.scope : user() ? "user" : props.project;
    const done = await run({
      cmd: "save_skill",
      name: skillName,
      project: scope === "user" ? null : (scope ?? null),
      text: current(),
    });
    if (!done.ok) return toast(done.text || t("ext.skill_save_failed"));
    toast(t("ext.skill_saved", { name: skillName }));
    props.onSaved();
    props.onClose();
  };

  return (
    <div class="sheet-scrim" onClick={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="sheet sk-ed" role="dialog" aria-label={props.name ?? t("ext.skill_new")}>
        <div class="sheet-head">
          <Show
            when={!props.name}
            fallback={
              <code>
                /{props.name}
                <Show when={skill() && !skill()?.editable}>
                  <span class="tg">{t("ext.read_only")}</span>
                </Show>
              </code>
            }
          >
            <input
              name="skill-name"
              class="input"
              placeholder={t("ext.skill_name_ph")}
              spellcheck={false}
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
            <Show when={props.project}>
              <select
                name="skill-scope"
                class="input"
                value={user() ? "user" : "project"}
                onChange={(e) => setUser(e.currentTarget.value === "user")}
              >
                <option value="project">{t("ext.scope_project", { p: props.project })}</option>
                <option value="user">{t("ext.scope_user")}</option>
              </select>
            </Show>
          </Show>
          <span class="sp" />
          <Show when={editable()}>
            <button class="btn sm primary" type="button" onClick={() => void save()}>
              {t("ext.save")}
            </button>
          </Show>
          <button class="btn ghost icon" type="button" title={t("ext.close")} onClick={props.onClose}>
            <Icon name="x" />
          </button>
        </div>
        <div class="sk-panes">
          <textarea
            name="skill-body"
            class="input mono"
            spellcheck={false}
            readOnly={!editable()}
            value={current()}
            aria-label="SKILL.md"
            onInput={(e) => setText(e.currentTarget.value)}
          />
          <div class="sk-prev">
            <Show when={parts().meta.description}>
              <p class="muted">{parts().meta.description}</p>
            </Show>
            <Markdown text={parts().body} />
          </div>
        </div>
      </div>
    </div>
  );
}

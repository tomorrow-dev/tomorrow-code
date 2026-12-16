//! The index the `Skill` tool's description carries: the names of the skills by domain, one
//! line for each hub (ADR 0025).

use super::{SkillDef, SkillSource};

const HEADER: &str = "The following skills are available for use with the Skill tool. Hubs, with \
                      what each covers, then the other skills by source:";

/// A hub's phrase is cut at this many characters.
const PHRASE_CHARS: usize = 80;

/// The skills a model sees, in the order of the index: stable from one turn to the next.
pub(crate) struct SkillIndex {
    hubs: Vec<(String, String)>,
    groups: Vec<(String, Vec<String>)>,
}

impl SkillIndex {
    /// The index of `defs`, those the model sees.
    pub(crate) fn new<'a>(defs: impl IntoIterator<Item = &'a SkillDef>) -> Self {
        let mut defs = defs.into_iter().collect::<Vec<_>>();
        defs.sort_by(|a, b| a.name().cmp(b.name()));
        let hubs = defs
            .iter()
            .filter(|def| def.is_hub())
            .map(|def| (def.name().to_owned(), Self::phrase(def)))
            .collect();
        Self {
            hubs,
            groups: Self::groups(&defs),
        }
    }

    /// The index within `cap` characters: the groups cut from the end, the hubs kept.
    pub(crate) fn render(&self, cap: usize) -> String {
        if self.hubs.is_empty() && self.groups.is_empty() {
            return String::new();
        }
        let mut out = HEADER.to_owned();
        for (name, phrase) in &self.hubs {
            out.push_str(&Self::hub_line(name, phrase));
        }
        let all = self.groups.iter().map(|(_, n)| n.len()).sum::<usize>();
        let full = self.fit(out.clone(), usize::MAX, all);
        if full.chars().count() <= cap {
            return full;
        }
        self.fit(out, cap, all)
    }

    fn hub_line(name: &str, phrase: &str) -> String {
        format!("\n{name} — {phrase}")
    }

    /// What a hub covers: its description to the first sentence, cut short.
    fn phrase(def: &SkillDef) -> String {
        let text = def.description();
        let end = [". ", " - "]
            .iter()
            .filter_map(|stop| text.find(stop))
            .min()
            .unwrap_or(text.len());
        let first = text[..end].trim_end_matches('.').trim();
        match first.chars().count() > PHRASE_CHARS {
            true => first.chars().take(PHRASE_CHARS).collect::<String>(),
            false => first.to_owned(),
        }
    }

    /// The names of the skills that are not hubs: the project, the user, each plugin, then the
    /// sources the settings opted into.
    fn groups(defs: &[&SkillDef]) -> Vec<(String, Vec<String>)> {
        let mut groups = Vec::<(String, Vec<String>)>::new();
        let mut put = |label: String, name: &str| match groups.iter_mut().find(|g| g.0 == label) {
            Some(group) => group.1.push(name.to_owned()),
            None => groups.push((label, vec![name.to_owned()])),
        };
        for def in defs.iter().filter(|def| !def.is_hub()) {
            let label = match def.source() {
                SkillSource::Project => "project".to_owned(),
                SkillSource::User => "user".to_owned(),
                SkillSource::Plugin => def.name().split(':').next().unwrap_or_default().to_owned(),
                SkillSource::Bundled => "tmrw".to_owned(),
                SkillSource::Codex => "codex".to_owned(),
                SkillSource::Opencode => "opencode".to_owned(),
                SkillSource::Added => "added".to_owned(),
                SkillSource::Mcp => "mcp".to_owned(),
            };
            put(label, def.name());
        }
        let rank = |label: &str| match label {
            "project" => 0,
            "user" => 1,
            "tmrw" | "codex" | "opencode" | "added" | "mcp" => 3,
            _ => 2,
        };
        groups.sort_by(|a, b| (rank(&a.0), &a.0).cmp(&(rank(&b.0), &b.0)));
        groups
    }

    /// `out` with the groups under it, within `cap` characters; the names that do not fit
    /// (`total` of them in all) are counted in a closing line.
    fn fit(&self, mut out: String, cap: usize, total: usize) -> String {
        let marker = |n: usize| format!("\n(+{n} more: /skills lists them)");
        let room = match cap == usize::MAX {
            true => cap,
            false => cap.saturating_sub(marker(total).chars().count()),
        };
        let mut used = out.chars().count();
        let mut left = total;
        let mut full = false;
        for (label, names) in &self.groups {
            let head = format!("\n{label}: ");
            let mut any = false;
            for name in names {
                let piece = match any {
                    true => format!(", {name}"),
                    false => format!("{head}{name}"),
                };
                let cost = piece.chars().count();
                full = full || used.saturating_add(cost) > room;
                if full {
                    continue;
                }
                out.push_str(&piece);
                used += cost;
                any = true;
                left -= 1;
            }
        }
        if left > 0 {
            out.push_str(&marker(left));
        }
        out
    }
}

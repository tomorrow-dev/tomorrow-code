//! The sentence a person tells about a new project, read by rules: what kind of project it is,
//! its stack, whether it keeps state, and the starting items that fit.

/// One starting item: its title, what makes it done, and the text it carries.
pub(super) struct Starter {
    pub title: String,
    pub criteria: Vec<String>,
    pub body: String,
}

/// The kind of project, which sets the texts of the main item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Cli,
    Service,
    Library,
    Web,
    Other,
}

impl Kind {
    const ORDER: [Kind; 4] = [Kind::Cli, Kind::Service, Kind::Library, Kind::Web];

    fn words(self) -> &'static [&'static str] {
        match self {
            Kind::Cli => &["cli", "commande", "command", "terminal"],
            Kind::Service => &["api", "serveur", "server", "backend", "http"],
            Kind::Library => &["bibliothèque", "bibliotheque", "library", "crate", "package"],
            Kind::Web => &[
                "web",
                "react",
                "vue",
                "svelte",
                "next",
                "vite",
                "site",
                "navigateur",
                "frontend",
            ],
            Kind::Other => &[],
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Kind::Cli => "Commande principale",
            Kind::Service => "Point d'entrée principal",
            Kind::Library => "API principale",
            Kind::Web => "Écran principal",
            Kind::Other => "Fonctionnalité centrale",
        }
    }

    fn criteria(self) -> [&'static str; 2] {
        match self {
            Kind::Cli => [
                "`--help` décrit l'usage et les options",
                "Une entrée invalide donne un message clair et un code de sortie non nul",
            ],
            Kind::Service => [
                "Le point d'entrée répond avec le bon code HTTP et un corps documenté",
                "Une requête invalide reçoit une erreur 4xx explicite",
            ],
            Kind::Library => [
                "Un exemple du README utilise l'API publique",
                "Une entrée invalide donne une erreur",
            ],
            Kind::Web => [
                "La fonctionnalité se fait de bout en bout depuis l'écran",
                "L'état vide est expliqué à l'écran",
            ],
            Kind::Other => [
                "La fonctionnalité marche de bout en bout",
                "Un cas d'erreur courant est expliqué",
            ],
        }
    }
}

const STACK: [(&[&str], &str); 10] = [
    (&["typescript"], "TypeScript"),
    (&["react"], "React"),
    (&["next", "nextjs"], "Next.js"),
    (&["vue"], "Vue"),
    (&["svelte"], "Svelte"),
    (&["vite"], "Vite"),
    (&["rust"], "Rust"),
    (&["python"], "Python"),
    (&["node", "nodejs"], "Node.js"),
    (&["go", "golang"], "Go"),
];

/// Whole words that tell the project keeps state; those ending in `*` are prefixes.
const STATE: [&str; 16] = [
    "données",
    "data",
    "sauvegard*",
    "enregistr*",
    "persist*",
    "stock*",
    "localstorage",
    "sqlite",
    "postgres*",
    "database",
    "historique",
    "history",
    "favoris",
    "tâche*",
    "todo",
    "task*",
];

const TASKS: [&str; 3] = ["tâche*", "todo", "task*"];

const MARKERS: [&str; 5] = [" : ", " qui ", " pour ", " that ", " to "];
const STOP: [&str; 16] = [
    "à", "de", "d'", "des", "du", "la", "le", "les", "un", "une", "et", "ou", "en", "pour", "avec",
    "partir",
];
const CORE_MAX: usize = 72;

pub(super) struct Brief {
    text: String,
    words: Vec<String>,
}

impl Brief {
    pub(super) fn new(goal: &str) -> Self {
        let text = goal.trim().to_owned();
        let words = text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect();
        Self { text, words }
    }

    fn has(&self, patterns: &[&str]) -> bool {
        self.words.iter().any(|w| {
            patterns.iter().any(|p| match p.strip_suffix('*') {
                Some(prefix) => w.starts_with(prefix),
                None => w == p,
            })
        })
    }

    pub(super) fn kind(&self) -> Kind {
        Kind::ORDER
            .into_iter()
            .find(|kind| self.has(kind.words()))
            .unwrap_or(Kind::Other)
    }

    pub(super) fn stack(&self) -> Vec<&'static str> {
        STACK
            .iter()
            .filter(|(words, _)| self.has(words))
            .map(|(_, name)| *name)
            .collect()
    }

    pub(super) fn keeps_state(&self) -> bool {
        self.has(&STATE)
    }

    /// What the main feature does, in the words of the sentence: first sentence without
    /// parentheses, after its first marker, short, without a trailing filler word.
    pub(super) fn core_title(&self) -> String {
        let mut text = String::new();
        let mut depth = 0usize;
        for c in self.text.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ if depth == 0 => text.push(c),
                _ => {}
            }
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let end = text
            .char_indices()
            .find(|&(at, c)| {
                matches!(c, '.' | '!' | '?') && text[at + c.len_utf8()..].starts_with(' ')
            })
            .map_or(text.len(), |(at, _)| at);
        let sentence = text[..end].trim_end_matches(['.', '!', '?', ' ']);
        let start = MARKERS
            .iter()
            .filter_map(|m| sentence.find(m).map(|at| at + m.len()))
            .min()
            .unwrap_or(0);
        let mut core = String::new();
        for word in sentence[start..].split(' ') {
            let extra = usize::from(!core.is_empty()) + word.chars().count();
            if core.chars().count() + extra > CORE_MAX {
                break;
            }
            if !core.is_empty() {
                core.push(' ');
            }
            core.push_str(word);
        }
        let mut words: Vec<&str> = core.split(' ').collect();
        while words.len() > 1 && words.last().is_some_and(|w| STOP.contains(w)) {
            words.pop();
        }
        words.join(" ")
    }

    pub(super) fn starters(&self) -> Vec<Starter> {
        let kind = self.kind();
        let stack = self.stack();
        let setup = if stack.is_empty() {
            "Initialiser le projet".to_owned()
        } else {
            format!("Initialiser le projet ({})", stack.join(" + "))
        };
        let feature = if self.has(&TASKS) {
            "Afficher et gérer la liste des tâches".to_owned()
        } else {
            format!("{} : {}", kind.prefix(), self.core_title())
        };
        let own = |texts: &[&str]| texts.iter().map(|t| (*t).to_owned()).collect();
        let mut items = vec![
            Starter {
                title: setup,
                criteria: own(&[
                    "Le projet s'installe et se lance avec une seule commande",
                    "Le README dit comment le lancer",
                ]),
                body: String::new(),
            },
            Starter {
                title: feature,
                criteria: kind.criteria().iter().map(|t| (*t).to_owned()).collect(),
                body: self.text.clone(),
            },
        ];
        let state = self.keeps_state();
        if state {
            items.push(Starter {
                title: "Garder les données entre deux lancements".to_owned(),
                criteria: own(&[
                    "Ce qui est saisi est encore là après un rechargement",
                    "Une donnée illisible ne casse pas le démarrage",
                ]),
                body: String::new(),
            });
        }
        items.push(Starter {
            title: "Ajouter les tests".to_owned(),
            criteria: own(&[
                "Une commande lance tous les tests",
                if state {
                    "La fonctionnalité centrale, cas d'erreur compris, et la persistance sont couvertes"
                } else {
                    "La fonctionnalité centrale est couverte, cas d'erreur compris"
                },
            ]),
            body: String::new(),
        });
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracked::item::Status;
    use crate::tracked::store::TrackedStore;

    const CSVSTAT: &str = "csvstat, un CLI Python qui lit un CSV et affiche les statistiques de chaque colonne (type, nuls, min, max, moyenne, valeurs fréquentes).";
    const MDTOC: &str = "mdtoc, un CLI Rust qui génère ou met à jour la table des matières d'un fichier Markdown à partir de ses titres.";
    const CARNET: &str = "Un carnet de lecture web (Vite + React, données en localStorage) : ajouter un livre, le noter, suivre ce qu'on lit.";

    fn titles(goal: &str) -> Vec<String> {
        Brief::new(goal).starters().into_iter().map(|s| s.title).collect()
    }

    #[test]
    fn csvstat_is_a_stateless_cli() {
        let brief = Brief::new(CSVSTAT);
        assert_eq!(brief.kind(), Kind::Cli);
        assert_eq!(
            titles(CSVSTAT),
            [
                "Initialiser le projet (Python)",
                "Commande principale : lit un CSV et affiche les statistiques de chaque colonne",
                "Ajouter les tests"
            ]
        );
        assert!(brief
            .starters()
            .iter()
            .all(|s| s.criteria.iter().all(|c| !c.contains("écran"))));
    }

    #[test]
    fn mdtoc_is_a_stateless_cli() {
        assert_eq!(Brief::new(MDTOC).kind(), Kind::Cli);
        let titles = titles(MDTOC);
        assert_eq!(titles.len(), 3);
        assert_eq!(
            titles[1],
            "Commande principale : génère ou met à jour la table des matières d'un fichier Markdown"
        );
    }

    #[test]
    fn carnet_is_a_web_app_that_keeps_state() {
        let brief = Brief::new(CARNET);
        assert_eq!(brief.kind(), Kind::Web);
        assert!(brief.stack().contains(&"React") && brief.stack().contains(&"Vite"));
        let titles = titles(CARNET);
        assert_eq!(titles.len(), 4);
        assert!(titles.contains(&"Garder les données entre deux lancements".to_owned()));
        assert_eq!(
            titles[1],
            "Écran principal : ajouter un livre, le noter, suivre ce qu'on lit"
        );
    }

    #[test]
    fn a_todo_app_keeps_its_title_and_state() {
        let titles = titles("une todo app React");
        assert_eq!(titles[1], "Afficher et gérer la liste des tâches");
        assert!(titles.contains(&"Garder les données entre deux lancements".to_owned()));
    }

    #[test]
    fn stack_and_kind_read_whole_words() {
        assert_eq!(Brief::new("un algo de tri en Python").stack(), ["Python"]);
        let api = Brief::new("une API Rust pour le contexte");
        assert_eq!(api.stack(), ["Rust"]);
        assert_eq!(api.kind(), Kind::Service);
    }

    #[test]
    fn the_store_writes_the_whole_brief_in_the_body() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        assert_eq!(store.append_starters(CSVSTAT).unwrap().items, 3);
        let items = store.items().unwrap();
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|i| i.status == Status::Proposed));
        let main = items.iter().find(|i| i.title.starts_with("Commande")).unwrap();
        assert!(main.body.contains(CSVSTAT));
    }
}

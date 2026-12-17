//! The typed schema of the settings: each one with its key, its type, its default, what it
//! accepts, the scopes it can be set in, and its labels in French and English. The terminal
//! (`/config`), the CLI (`tmrw config`) and, later, the web client read this one list; a setting
//! that is not here is not a setting.

use std::fmt;
use std::str::FromStr;

use serde_json::Value;

/// The language of the labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Fr,
    En,
}

impl Lang {
    /// French when the locale (`LC_ALL`, `LC_MESSAGES`, `LANG`, the first one set) says `fr`,
    /// English otherwise.
    pub fn detect(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|var| lookup(var).filter(|value| !value.is_empty()));
        match locale {
            Some(locale) if locale.to_ascii_lowercase().starts_with("fr") => Self::Fr,
            _ => Self::En,
        }
    }

    /// The language a person names, as Claude Code's `language` setting does (`Français`,
    /// `french`, `fr`, `English`…); `None` for one tmrw does not speak.
    pub fn spoken(name: &str) -> Option<Self> {
        match name.trim().to_lowercase().as_str() {
            "fr" | "français" | "francais" | "french" => Some(Self::Fr),
            "en" | "english" | "anglais" => Some(Self::En),
            _ => None,
        }
    }

    /// The language the `lang` setting forces (`fr`, `en`); with `auto` or no value, the one of
    /// the locale.
    pub fn chosen(setting: Option<&str>, lookup: impl Fn(&str) -> Option<String>) -> Self {
        match setting {
            Some("fr") => Self::Fr,
            Some("en") => Self::En,
            _ => Self::detect(lookup),
        }
    }

    /// `fr` in French, `en` in English.
    pub fn pick<T>(self, fr: T, en: T) -> T {
        match self {
            Self::Fr => fr,
            Self::En => en,
        }
    }
}

/// A text in both languages. A `{}` in it is a place for a value, filled by [`Self::fill`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Localized {
    fr: &'static str,
    en: &'static str,
}

impl Localized {
    pub const fn new(fr: &'static str, en: &'static str) -> Self {
        Self { fr, en }
    }

    pub fn get(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => self.fr,
            Lang::En => self.en,
        }
    }

    /// The text in `lang`, each `{}` replaced by the next of `values`, in order.
    pub fn fill(&self, lang: Lang, values: &[&dyn fmt::Display]) -> String {
        values
            .iter()
            .fold(self.get(lang).to_owned(), |text, value| {
                text.replacen("{}", &value.to_string(), 1)
            })
    }
}

/// How the settings are grouped on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Accounts,
    Models,
    Context,
    Agents,
    Advanced,
    Interface,
}

impl Group {
    /// In the order shown.
    pub const ALL: [Group; 6] = [
        Self::Accounts,
        Self::Models,
        Self::Context,
        Self::Agents,
        Self::Advanced,
        Self::Interface,
    ];

    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Self::Accounts => Localized::new("Comptes et bascule", "Accounts"),
            Self::Models => Localized::new("Modèles et points d'accès", "Models and endpoints"),
            Self::Context => Localized::new("Contexte", "Context"),
            Self::Agents => Localized::new("Agents et parallélisme", "Agents and parallelism"),
            Self::Advanced => Localized::new("Avancé", "Advanced"),
            Self::Interface => Localized::new("Interface", "Interface"),
        }
        .get(lang)
    }
}

/// What a setting holds when it is left to the machine: the value is worked out at each start
/// from the machine profile, and a value set by hand always wins.
pub const AUTO: &str = "auto";

/// Where a value can live. A more specific one overrides the ones before it in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScopeKind {
    User,
    Project,
    Objective,
}

/// A place a value is set: the user's `tmrw.jsonc`, the project's, or one objective of the
/// project (`objectives.<id>` in the project file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    User,
    Project,
    Objective(String),
}

impl Scope {
    pub fn kind(&self) -> ScopeKind {
        match self {
            Self::User => ScopeKind::User,
            Self::Project => ScopeKind::Project,
            Self::Objective(_) => ScopeKind::Objective,
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::User => f.write_str("user"),
            Self::Project => f.write_str("project"),
            Self::Objective(id) => write!(f, "objective:{id}"),
        }
    }
}

impl FromStr for Scope {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "user" => Ok(Self::User),
            "project" => Ok(Self::Project),
            _ => match text.strip_prefix("objective:") {
                Some(id) if !id.is_empty() => Ok(Self::Objective(id.to_owned())),
                _ => Err(format!(
                    "`{text}` is not a scope: use user, project or objective:<id>"
                )),
            },
        }
    }
}

/// What a setting holds, and what it accepts.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A non-empty text.
    Text {
        default: Option<&'static str>,
    },
    Bool {
        default: bool,
    },
    /// A number, whole or not, from `min` to `max`.
    Number {
        min: f64,
        max: f64,
        default: f64,
    },
    /// A whole number from `min` to `max`.
    Integer {
        min: i64,
        max: i64,
        default: i64,
    },
    /// One of `options`.
    Choice {
        options: &'static [&'static str],
        default: &'static str,
    },
    /// Named records, each an object. The scopes add up: the more specific one overrides a
    /// record field by field.
    Table,
    /// [`AUTO`], or a whole number from `min` to `max`.
    AutoInteger {
        min: i64,
        max: i64,
    },
    /// [`AUTO`], or a non-empty text.
    AutoText,
    /// One JSON object, replaced as a whole by the more specific scope.
    Object,
    /// A JSON object of settings of its own, some of them objects too. The scopes add up: the
    /// more specific one overrides it field by field, down to the leaves.
    Section,
    /// A list of texts. The scopes add up: the more specific one only adds to it.
    List,
    /// An amount of dollars, more than 0; nothing by default.
    Usd,
}

/// Why a value is not acceptable for a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueError(String);

impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ValueError {}

impl Kind {
    /// What the setting is worth when no file sets it; `None` when nothing stands for it.
    pub fn default_value(&self) -> Option<Value> {
        match *self {
            Self::Text { default } => default.map(Value::from),
            Self::Bool { default } => Some(Value::from(default)),
            Self::Number { default, .. } => Some(Value::from(default)),
            Self::Integer { default, .. } => Some(Value::from(default)),
            Self::Choice { default, .. } => Some(Value::from(default)),
            Self::Table | Self::Object | Self::Section | Self::List | Self::Usd => None,
            Self::AutoInteger { .. } | Self::AutoText => Some(Value::from(AUTO)),
        }
    }

    /// Whether the kind can be left to the machine.
    pub fn can_be_auto(&self) -> bool {
        matches!(self, Self::AutoInteger { .. } | Self::AutoText)
    }

    /// What a user may type for it, in a few words.
    pub fn expects(&self) -> String {
        match self {
            Self::Text { .. } => "a text".to_owned(),
            Self::Bool { .. } => "true or false".to_owned(),
            Self::Number { min, max, .. } => format!("a number from {min} to {max}"),
            Self::Integer { min, max, .. } => format!("a whole number from {min} to {max}"),
            Self::Choice { options, .. } => format!("one of {}", options.join(", ")),
            Self::Table => "a JSON object of named objects".to_owned(),
            Self::AutoInteger { min, max } => {
                format!("auto or a whole number from {min} to {max}")
            }
            Self::AutoText => "auto or a text".to_owned(),
            Self::Object | Self::Section => "a JSON object".to_owned(),
            Self::List => "a JSON list of texts".to_owned(),
            Self::Usd => "an amount of dollars, more than 0".to_owned(),
        }
    }

    /// The words a user picks from, when the kind has a closed list of them.
    pub fn options(&self) -> Option<Vec<&'static str>> {
        match self {
            Self::Bool { .. } => Some(vec!["true", "false"]),
            Self::Choice { options, .. } => Some(options.to_vec()),
            _ => None,
        }
    }

    fn accept(&self, value: &Value) -> Result<(), ValueError> {
        let accepted = match (self, value) {
            (Self::Text { .. }, Value::String(text)) => !text.is_empty(),
            (Self::Bool { .. }, Value::Bool(_)) => true,
            (Self::Number { min, max, .. }, Value::Number(number)) => number
                .as_f64()
                .is_some_and(|number| (*min..=*max).contains(&number)),
            (Self::Integer { min, max, .. }, Value::Number(number)) => number
                .as_i64()
                .is_some_and(|number| (*min..=*max).contains(&number)),
            (Self::Choice { options, .. }, Value::String(text)) => options.contains(&text.as_str()),
            (Self::Table, Value::Object(records)) => records.values().all(Value::is_object),
            (Self::AutoInteger { min, max }, Value::Number(number)) => number
                .as_i64()
                .is_some_and(|number| (*min..=*max).contains(&number)),
            (Self::AutoInteger { .. }, Value::String(text)) => text == AUTO,
            (Self::AutoText, Value::String(text)) => !text.is_empty(),
            (Self::Object | Self::Section, Value::Object(_)) => true,
            (Self::List, Value::Array(items)) => items.iter().all(Value::is_string),
            (Self::Usd, Value::Number(number)) => number
                .as_f64()
                .is_some_and(|usd| usd.is_finite() && usd > 0.0),
            _ => false,
        };
        if accepted {
            Ok(())
        } else {
            Err(ValueError(format!("expected {}", self.expects())))
        }
    }

    /// The value a user typed. A text is taken as it is; the other kinds are read as JSON, except
    /// that a choice is a bare word.
    fn parse(&self, raw: &str) -> Result<Value, ValueError> {
        let value = match self {
            Self::Text { .. } | Self::Choice { .. } | Self::AutoText => {
                Value::String(raw.to_owned())
            }
            Self::AutoInteger { .. } if raw == AUTO => Value::String(raw.to_owned()),
            Self::Bool { .. }
            | Self::Integer { .. }
            | Self::Number { .. }
            | Self::Table
            | Self::Object
            | Self::Section
            | Self::List
            | Self::Usd
            | Self::AutoInteger { .. } => serde_json::from_str(raw)
                .map_err(|_| ValueError(format!("expected {}", self.expects())))?,
        };
        self.accept(&value)?;
        Ok(value)
    }
}

/// One setting. Built in the schema only: the fields are private.
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    key: &'static str,
    group: Group,
    kind: Kind,
    scopes: &'static [ScopeKind],
    label: Localized,
    description: Localized,
}

impl Setting {
    pub const fn new(
        key: &'static str,
        group: Group,
        kind: Kind,
        scopes: &'static [ScopeKind],
        label: Localized,
        description: Localized,
    ) -> Self {
        Self {
            key,
            group,
            kind,
            scopes,
            label,
            description,
        }
    }

    /// The key of the setting in `tmrw.jsonc`.
    pub fn key(&self) -> &'static str {
        self.key
    }

    pub fn group(&self) -> Group {
        self.group
    }

    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    pub fn label(&self, lang: Lang) -> &'static str {
        self.label.get(lang)
    }

    pub fn description(&self, lang: Lang) -> &'static str {
        self.description.get(lang)
    }

    /// The scopes the setting can be set in, from the least to the most specific.
    pub fn scopes(&self) -> &'static [ScopeKind] {
        self.scopes
    }

    pub fn allows(&self, scope: &Scope) -> bool {
        self.scopes.contains(&scope.kind())
    }

    pub fn default_value(&self) -> Option<Value> {
        self.kind.default_value()
    }

    /// Whether `value` leaves the setting to the machine.
    pub fn is_auto(&self, value: &Value) -> bool {
        self.kind.can_be_auto() && value.as_str() == Some(AUTO)
    }

    /// The value for what a user typed.
    ///
    /// # Errors
    /// The text is not acceptable for the setting.
    pub fn parse(&self, raw: &str) -> Result<Value, ValueError> {
        self.kind.parse(raw)
    }

    /// Whether a value read from a file is acceptable.
    ///
    /// # Errors
    /// The value is not acceptable for the setting.
    pub fn accept(&self, value: &Value) -> Result<(), ValueError> {
        self.kind.accept(value)
    }

    /// Lays `layers`, from the least to the most specific, over each other: the last one that
    /// sets a value wins, except for a table, which is merged record by record and field by
    /// field. Returns the value and the indexes of the layers it comes from.
    pub(crate) fn combine<'a>(
        &self,
        layers: impl IntoIterator<Item = Option<&'a Value>>,
    ) -> (Option<Value>, Vec<usize>) {
        let mut merged: Option<Value> = None;
        let mut from = Vec::new();
        for (at, layer) in layers.into_iter().enumerate() {
            let Some(value) = layer.filter(|value| !value.is_null()) else {
                continue;
            };
            match (&self.kind, &mut merged, value) {
                (Kind::Table, Some(Value::Object(into)), Value::Object(records)) => {
                    for (name, fields) in records {
                        match (into.get_mut(name), fields) {
                            (Some(Value::Object(into)), Value::Object(fields)) => {
                                into.extend(fields.clone());
                            }
                            _ => {
                                into.insert(name.clone(), fields.clone());
                            }
                        }
                    }
                    from.push(at);
                }
                (Kind::Section, Some(Value::Object(into)), Value::Object(fields)) => {
                    merge_fields(into, fields);
                    from.push(at);
                }
                (Kind::List, Some(Value::Array(into)), Value::Array(items)) => {
                    into.extend(
                        items
                            .iter()
                            .filter(|item| !into.contains(item))
                            .cloned()
                            .collect::<Vec<_>>(),
                    );
                    from.push(at);
                }
                _ => {
                    merged = Some(value.clone());
                    from = vec![at];
                }
            }
        }
        (merged, from)
    }
}

/// Lays `fields` over `into`: an object meets an object field by field, anything else replaces.
fn merge_fields(
    into: &mut serde_json::Map<String, Value>,
    fields: &serde_json::Map<String, Value>,
) {
    for (name, value) in fields {
        match (into.get_mut(name), value) {
            (Some(Value::Object(into)), Value::Object(fields)) => merge_fields(into, fields),
            _ => {
                into.insert(name.clone(), value.clone());
            }
        }
    }
}

const USER_AND_PROJECT: &[ScopeKind] = &[ScopeKind::User, ScopeKind::Project];
const USER: &[ScopeKind] = &[ScopeKind::User];
const PROJECT: &[ScopeKind] = &[ScopeKind::Project];
const INHERITED: &[ScopeKind] = &[ScopeKind::User, ScopeKind::Project, ScopeKind::Objective];

/// What `tmrw.jsonc` says today. It grows with the features: a setting is added here when the
/// code reads it. The ones that are `auto` are worked out from the machine profile (`Tuning`).
static SETTINGS: [Setting; 77] = [
    Setting::new(
        "budget",
        Group::Agents,
        Kind::Usd,
        INHERITED,
        Localized::new("Budget de session ($)", "Session budget ($)"),
        Localized::new(
            "Dollars au prix catalogue qu'une session dépense avec ses sous-agents. À 100 % elle \
             conclut, sans outils ; à 120 % elle s'arrête. Le pied montre le coût dès 50 %. \
             L'objectif l'emporte sur le projet, le projet sur l'utilisateur ; « Arrêter au-delà \
             de » d'une nouvelle session l'emporte sur tous. Sans valeur, aucun budget.",
            "Dollars at list prices a session spends with its subagents. At 100% it concludes, \
             without tools; at 120% it stops. The footer shows the cost from 50%. The objective \
             overrides the project, the project the user; \"Stop beyond\" of a new session \
             overrides them all. With no value, no budget.",
        ),
    ),
    Setting::new(
        "boundary",
        Group::Agents,
        Kind::List,
        USER_AND_PROJECT,
        Localized::new("Frontière de décision", "Decision boundary"),
        Localized::new(
            "Règles en syntaxe Claude Code (`Bash(gh pr merge *)`) de ce que seule une personne \
             laisse passer, dans tous les modes, `bypassPermissions` compris. Le projet ne peut \
             qu'ajouter. Par défaut : fusion (`gh pr merge`), nouvelle dépendance, `push --force`.",
            "Claude Code rules (`Bash(gh pr merge *)`) for what only a person lets run, in every \
             mode, `bypassPermissions` included. A project can only add to them. By default: a \
             merge (`gh pr merge`), a new dependency, `push --force`.",
        ),
    ),
    Setting::new(
        "account",
        Group::Accounts,
        Kind::Text { default: None },
        USER_AND_PROJECT,
        Localized::new("Compte par défaut", "Default account"),
        Localized::new(
            "Compte nommé utilisé en priorité (voir `tmrw auth list`). `--account` l'emporte ; \
             sans valeur, le compte par défaut du fournisseur s'applique.",
            "Named account used first (see `tmrw auth list`). `--account` overrides it; with no \
             value, the provider's default account applies.",
        ),
    ),
    Setting::new(
        "eurPer100Usd",
        Group::Accounts,
        Kind::Integer {
            min: 1,
            max: 1_000,
            default: 86,
        },
        USER,
        Localized::new("Taux euro-dollar", "Euro-dollar rate"),
        Localized::new(
            "Euros pour 100 dollars : le coût d'un compte API s'affiche en euros à ce taux, \
             sans appel réseau.",
            "Euros for 100 dollars: the cost of an API account shows in euros at this rate, with \
             no network call.",
        ),
    ),
    Setting::new(
        "endpoints",
        Group::Models,
        Kind::Table,
        USER_AND_PROJECT,
        Localized::new("Points d'accès compatibles", "Compatible endpoints"),
        Localized::new(
            "Serveurs Chat Completions nommés (`base_url`, `api_key_env`, `models`, `local`, …), \
             appelés par `nom/modèle`. Le projet remplace l'utilisateur champ par champ.",
            "Named Chat Completions servers (`base_url`, `api_key_env`, `models`, `local`, …), \
             called as `name/model`. The project overrides the user field by field.",
        ),
    ),
    Setting::new(
        "executors",
        Group::Models,
        Kind::Table,
        USER_AND_PROJECT,
        Localized::new("Exécutants externes", "External executors"),
        Localized::new(
            "Commande de l'adaptateur ACP de chaque exécutant (`codex`, `claude-code`) : \
             `command`, `args`, `env`. Sans entrée, l'adaptateur est cherché dans le `PATH`. Le \
             projet remplace l'utilisateur champ par champ.",
            "The ACP adapter command of each executor (`codex`, `claude-code`): `command`, \
             `args`, `env`. Without an entry, the adapter is looked up in the `PATH`. The \
             project overrides the user field by field.",
        ),
    ),
    Setting::new(
        "router.mode",
        Group::Models,
        Kind::Choice {
            options: &["shadow", "on", "off"],
            default: "shadow",
        },
        USER_AND_PROJECT,
        Localized::new("Routeur", "Router"),
        Localized::new(
            "Le routeur compare le coût attendu de chaque modèle et effort. `shadow` calcule et \
             journalise ses décisions sans rien changer ; `on` les applique (modèle aux \
             frontières de contexte, modèle et effort des sous-agents, demandes d'effort) ; `off` \
             ne fait rien.",
            "The Router compares the expected cost of each model and effort. `shadow` calculates \
             and journals its decisions without changing anything; `on` applies them (the model \
             at context boundaries, the model and effort of subagents, requests for more effort); \
             `off` does nothing.",
        ),
    ),
    Setting::new(
        "skillRouter.threshold",
        Group::Models,
        Kind::Number {
            min: 0.0,
            max: 100.0,
            default: 6.5,
        },
        USER_AND_PROJECT,
        Localized::new("Seuil du routeur de skills", "Skill router threshold"),
        Localized::new(
            "Le score à partir duquel le routeur propose une skill avant un tour. Plus haut, il \
             propose moins ; `/skill-doctor` conseille une valeur d'après les 7 derniers jours.",
            "The score from which the skill router proposes a skill before a turn. Higher \
             proposes fewer; `/skill-doctor` advises a value from the last 7 days.",
        ),
    ),
    Setting::new(
        "context",
        Group::Context,
        Kind::Section,
        USER_AND_PROJECT,
        Localized::new("Moteur de contexte", "Context engine"),
        Localized::new(
            "Réglages du contexte, champ par champ. `autocompact` (`true`, `false` ou les \
             tokens où commence la zone de qualité ; `/autocompact` le change en séance), \
             `quality_tokens`, `hard_percent` (plafond dur, en % de la fenêtre), `margin`, \
             `quality_weight`, `latency_weight`, `horizon_turns` (`auto` ou un nombre), \
             `cold_cleanup` (nettoyer à froid) et `prices` (`read`, `write`, `output`, \
             `ttl_secs`) règlent le modèle de coût qui décide des réécritures. `tool_output` \
             borne les résultats d'outils : `budget_tokens` (25 000 par défaut, 7 500 pour \
             Bash), `preview_chars` (2 000) et `per_tool` (`{ \"Bash\": 5000 }`, en tokens). \
             Au-delà, le modèle reçoit un aperçu et `output:<id>`, que Read et Grep relisent ; \
             `summarize: true` y ajoute le résumé du petit modèle (désactivé par défaut). \
             `relay` (`enabled`, `margin_seconds`, `max_prepare`) prépare un résumé pendant \
             l'absence, `keepalive` (`enabled`, `max_pings`) garde le cache au chaud, \
             `fork.stagger_ms` borne l'attente des sous-agents d'un même lancement et \
             `stagnation` (`repeats`, 3 appels identiques ; `idle_steps`, 8 pas sans \
             changement) dit quand la session doit replanifier.",
            "Context settings, field by field. `autocompact` (`true`, `false` or the tokens \
             where the quality zone starts; `/autocompact` changes it in a session), \
             `quality_tokens`, `hard_percent` (hard ceiling, in % of the window), `margin`, \
             `quality_weight`, `latency_weight`, `horizon_turns` (`auto` or a number), \
             `cold_cleanup` (clean up when cold) and `prices` (`read`, `write`, `output`, \
             `ttl_secs`) tune the cost model that decides the rewrites. `tool_output` bounds \
             tool results: `budget_tokens` (25,000 by default, 7,500 for Bash), \
             `preview_chars` (2,000) and `per_tool` (`{ \"Bash\": 5000 }`, in tokens). Past \
             it, the model gets a preview and `output:<id>`, which Read and Grep read back; \
             `summarize: true` adds a summary by the small model (off by default). \
             `relay` (`enabled`, `margin_seconds`, `max_prepare`) prepares a summary while \
             the person is away, `keepalive` (`enabled`, `max_pings`) keeps the cache warm, \
             `fork.stagger_ms` bounds the wait of the subagents of one fan-out and \
             `stagnation` (`repeats`, 3 identical calls; `idle_steps`, 8 steps without a \
             change) says when the session must replan.",
        ),
    ),
    Setting::new(
        "inbox",
        Group::Agents,
        Kind::Section,
        USER_AND_PROJECT,
        Localized::new("Inbox", "Inbox"),
        Localized::new(
            "Décisions en attente des sessions sans client. `delay` (secondes, 3600 par défaut) \
             est l'attente avant que la recommandation d'une question s'applique seule.",
            "Decisions that wait for sessions without a client. `delay` (seconds, 3600 by \
             default) is how long a question waits before its recommendation applies by itself.",
        ),
    ),
    Setting::new(
        "level",
        Group::Agents,
        Kind::Choice {
            options: &["validate_all", "validate_deliveries", "autopilot"],
            default: "validate_deliveries",
        },
        PROJECT,
        Localized::new("Niveau d'autonomie", "Level of autonomy"),
        Localized::new(
            "Un seul choix par projet : `validate_all` (« Je valide tout » : sessions prudentes, \
             chaque fusion demandée), `validate_deliveries` (« Je valide les livraisons », le \
             défaut : sessions équilibrées, fusion demandée, relecteur à froid) ou `autopilot` \
             (« Autopilote » : sessions autonomes, fusion seule au vert). Il règle en coulisses \
             `autonomy`, `guardProfile` et `merge` du projet ; ces réglages \
             restent lus et l'emportent s'ils sont posés à la main (section Avancé). Écrit dans \
             `projects.<chemin absolu>.level` du fichier utilisateur.",
            "One choice per project: `validate_all` (\"Je valide tout\": prudent sessions, each \
             merge asked), `validate_deliveries` (\"Je valide les livraisons\", the default: \
             balanced sessions, merge asked, cold reviewer) or `autopilot` (\"Autopilote\": \
             autonomous sessions, merge by itself once green). It sets `autonomy`, \
             `guardProfile` and `merge` of the project behind the scenes; those are still \
             read and win when set by hand (Advanced section). Written to \
             `projects.<absolute path>.level` of the user file.",
        ),
    ),
    Setting::new(
        "autonomy",
        Group::Advanced,
        Kind::Choice {
            options: &["cautious", "balanced", "autonomous"],
            default: "cautious",
        },
        USER_AND_PROJECT,
        Localized::new("Autonomie", "Autonomy"),
        Localized::new(
            "Niveau d'autonomie des sessions : `cautious` (Prudent, mode `default`), `balanced` \
             (Équilibré, `acceptEdits`) ou `autonomous` (Autonome, `bypassPermissions` ; jamais \
             depuis un fichier de projet). `permissions.defaultMode` l'emporte, `--permission-mode` \
             aussi. Par projet, côté utilisateur : `projects.<chemin absolu>.autonomy` du fichier \
             utilisateur, que la page Réglages écrit pour un projet, l'emporte sur tous les \
             fichiers et peut être `autonomous`. La frontière (`boundary`) et l'irréversible \
             s'appliquent à tous les niveaux.",
            "Autonomy level of the sessions: `cautious` (Prudent, `default` mode), `balanced` \
             (Équilibré, `acceptEdits`) or `autonomous` (Autonome, `bypassPermissions`; never \
             from a project file). `permissions.defaultMode` wins, and so does \
             `--permission-mode`. Per project, on the user's side: `projects.<absolute \
             path>.autonomy` of the user file, which the Settings page writes for a project, wins \
             over every file and may be `autonomous`. The boundary (`boundary`) and the \
             irreversible apply at every level.",
        ),
    ),
    Setting::new(
        "default_permissions",
        Group::Agents,
        Kind::Text { default: None },
        USER_AND_PROJECT,
        Localized::new(
            "Profil de permissions par défaut",
            "Default permission profile",
        ),
        Localized::new(
            "Nom du profil de `permissions.profiles` posé sur `permissions` : ses listes de \
             règles s'y ajoutent, ses autres clés les remplacent. Un nom inconnu est une erreur.",
            "Name of the `permissions.profiles` profile laid over `permissions`: its rule lists \
             add to it, its other keys replace them. An unknown name is an error.",
        ),
    ),
    Setting::new(
        "permissions",
        Group::Agents,
        Kind::Section,
        USER_AND_PROJECT,
        Localized::new("Permissions", "Permissions"),
        Localized::new(
            "Règles `allow`, `ask`, `deny`, `defaultMode`, et `profiles` : des profils nommés \
             de mêmes clés, choisis par `default_permissions`.",
            "Rules `allow`, `ask`, `deny`, `defaultMode`, and `profiles`: named profiles with \
             the same keys, picked by `default_permissions`.",
        ),
    ),
    Setting::new(
        "autopilot.default",
        Group::Agents,
        Kind::Choice {
            options: &["on", "off"],
            default: "on",
        },
        USER_AND_PROJECT,
        Localized::new("Pilote par défaut", "Default pilot"),
        Localized::new(
            "Pilote d'un objectif du backlog que la personne n'a pas réglé : `on`, il enchaîne \
             les items cadrés et lance en parallèle les indépendants jusqu'aux places libres ; \
             `off`, il attend un « go ». Un mode choisi à la main sur l'objectif l'emporte.",
            "Pilot of a backlog objective the person did not set: `on`, it chains the framed \
             items and starts the independent ones in parallel up to the free places; `off`, it \
             waits for a \"go\". A mode set by hand on the objective wins.",
        ),
    ),
    Setting::new(
        "autopilot.priority",
        Group::Agents,
        Kind::Bool { default: false },
        USER_AND_PROJECT,
        Localized::new("Projet prioritaire", "Priority project"),
        Localized::new(
            "Quand les places ou le quota se tendent, le travail de ce projet en Autopilot part \
             avant celui des autres projets. Les sessions de la personne passent toujours avant.",
            "When places or quota run short, this project's Autopilot work starts before that \
             of the other projects. The person's own sessions always come first.",
        ),
    ),
    Setting::new(
        "autopilot.quotaBudget",
        Group::Agents,
        Kind::Integer {
            min: 0,
            max: 100,
            default: 0,
        },
        USER_AND_PROJECT,
        Localized::new("Budget de quota (%)", "Quota budget (%)"),
        Localized::new(
            "Part de la fenêtre la plus pleine du compte par défaut au-delà de laquelle \
             l'Autopilot du projet ne lance plus rien, dit par une note, jusqu'à la réouverture. \
             0 : pas de budget.",
            "Share of the default account's fullest window past which the Autopilot of the \
             project starts nothing more, said by a note, until it reopens. 0: no budget.",
        ),
    ),
    Setting::new(
        "autopilot.dayBudget",
        Group::Agents,
        Kind::Integer {
            min: 0,
            max: 10_000,
            default: 0,
        },
        USER_AND_PROJECT,
        Localized::new("Budget du jour ($)", "Day budget ($)"),
        Localized::new(
            "Dollars que l'Autopilot du projet dépense au plus sur une journée, depuis minuit ; \
             à 80 % une note prévient, à 100 % il se met en pause jusqu'au lendemain, sans rien \
             perdre. 0 : pas de budget.",
            "Dollars the Autopilot of the project spends at most over one day, from midnight; at \
             80 % a note warns, at 100 % it pauses until the next day, losing nothing. 0: no \
             budget.",
        ),
    ),
    Setting::new(
        "autopilot.hours",
        Group::Agents,
        Kind::Text { default: None },
        USER_AND_PROJECT,
        Localized::new("Plage horaire", "Hours"),
        Localized::new(
            "Heures où l'Autopilot du projet lance du travail, par exemple \"8-20\" (ou \"22-6\" \
             à cheval sur minuit) ; hors de la plage il se met en pause, sans rien perdre. Vide : \
             toute heure.",
            "Hours in which the Autopilot of the project starts work, such as \"8-20\" (or \
             \"22-6\" across midnight); outside them it pauses, losing nothing. Empty: any hour.",
        ),
    ),
    Setting::new(
        "autopilot.offHoursBudget",
        Group::Agents,
        Kind::Integer {
            min: 0,
            max: 10_000,
            default: 0,
        },
        USER_AND_PROJECT,
        Localized::new(
            "Budget de nuit et de week-end ($)",
            "Night and weekend budget ($)",
        ),
        Localized::new(
            "Dollars que l'Autopilot du projet dépense au plus sur une nuit (22 h → 7 h) ou un \
             week-end (vendredi 22 h → lundi 7 h), distincts du budget du jour ; atteint, il \
             s'arrête jusqu'au matin. Un bilan de la nuit est posé au matin. 0 : pas de budget.",
            "Dollars the Autopilot of the project spends at most over one night (22:00 → 07:00) \
             or weekend (Friday 22:00 → Monday 07:00), apart from the day budget; once reached \
             it stops until the morning. A report of the night is left in the morning. 0: no \
             budget.",
        ),
    ),
    Setting::new(
        "fleet.external",
        Group::Agents,
        Kind::Choice {
            options: &["both", "claude-code", "opencode", "none"],
            default: "both",
        },
        USER_AND_PROJECT,
        Localized::new("Sessions des autres outils", "Sessions of other tools"),
        Localized::new(
            "Sessions d'autres outils que la Vue, la recherche et `/resume` listent en lecture \
             seule : `claude-code` (`~/.claude/projects`), `opencode` (`opencode-v1.db`), les \
             deux (`both`, celles présentes sur la machine) ou aucune (`none`).",
            "Sessions of other tools the Vue, the search and `/resume` list read-only: \
             `claude-code` (`~/.claude/projects`), `opencode` (`opencode-v1.db`), both (`both`, \
             those present on the machine) or none (`none`).",
        ),
    ),
    Setting::new(
        "progress.interval",
        Group::Agents,
        Kind::Integer {
            min: 1,
            max: 1440,
            default: 30,
        },
        USER_AND_PROJECT,
        Localized::new("Intervalle de l'état poussé", "Progress interval"),
        Localized::new(
            "Minutes de travail autonome au bout desquelles une session pousse son état (fait, \
             en cours, suivant, ETA) quand rien d'autre ne l'a poussé.",
            "Minutes of autonomous work after which a session pushes its state (done, running, \
             next, ETA) when nothing else pushed it.",
        ),
    ),
    Setting::new(
        "askTimeoutMinutes",
        Group::Agents,
        Kind::Integer {
            min: 0,
            max: 10_080,
            default: 15,
        },
        USER_AND_PROJECT,
        Localized::new("Délai des questions", "Question timeout"),
        Localized::new(
            "Minutes au bout desquelles une question de l'agent restée sans réponse prend \
             l'option recommandée, comme si vous l'aviez choisie. 0 : jamais.",
            "Minutes after which a question of the agent nobody answered takes the recommended \
             option, as if you had picked it. 0: never.",
        ),
    ),
    Setting::new(
        "maxConcurrent",
        Group::Agents,
        Kind::AutoInteger { min: 1, max: 64 },
        INHERITED,
        Localized::new("Nœuds en parallèle", "Parallel nodes"),
        Localized::new(
            "Plafond facultatif des nœuds du graphe de tâches que le moteur fait tourner à la \
             fois. `auto` : pas de plafond, autant de nœuds que les cœurs et la mémoire libres en \
             tiennent. Un nœud ne démarre que si la charge, la mémoire, le disque et les fenêtres \
             d'abonnement le permettent.",
            "Optional ceiling of the task graph nodes the engine runs at once. `auto`: no \
             ceiling, as many nodes as the free cores and memory hold. A node starts only if the \
             load, the memory, the disk and the subscription windows allow it.",
        ),
    ),
    Setting::new(
        "executorModel",
        Group::Agents,
        Kind::Text { default: None },
        INHERITED,
        Localized::new("Modèle de l'exécutant", "Executor model"),
        Localized::new(
            "Modèle des phases qui écrivent le code d'un nœud du graphe (réaliser, corriger), \
             effort haut. Sans valeur : `claude-opus-5-5`. Après deux échecs, le nœud passe au \
             modèle fort.",
            "Model of the phases that write the code of a graph node (implement, fix), high \
             effort. With no value: `claude-opus-5-5`. After two failures the node moves to the \
             strong model.",
        ),
    ),
    Setting::new(
        "strongModel",
        Group::Agents,
        Kind::Text { default: None },
        INHERITED,
        Localized::new("Modèle fort du moteur", "Engine strong model"),
        Localized::new(
            "Modèle de l'exécutant après deux échecs. Sans valeur : `opus`.",
            "Model of the executor after two failures. With no value: `opus`.",
        ),
    ),
    Setting::new(
        "lightModel",
        Group::Agents,
        Kind::Text { default: None },
        INHERITED,
        Localized::new("Modèle des phases courtes", "Model of the short phases"),
        Localized::new(
            "Modèle du plan, de la relecture, de la démonstration du résultat, de la \
             supervision et du juge à froid, effort bas ou moyen. Sans valeur : \
             `claude-sonnet-5-5`. Le régler sur le modèle de l'exécutant fait tourner toutes les \
             phases sur lui.",
            "Model of the plan, the review, the show of the result, the supervision and the cold \
             judge, low or medium effort. With no value: `claude-sonnet-5-5`. Set to the executor \
             model, every phase runs on it.",
        ),
    ),
    Setting::new(
        "guardProfile",
        Group::Advanced,
        Kind::Choice {
            options: &["fast", "safe"],
            default: "fast",
        },
        INHERITED,
        Localized::new("Profil de garde", "Guard profile"),
        Localized::new(
            "Garde du moteur par nœud : `fast` fusionne dès que les preuves sont vertes (garde \
             complète par script, agent seulement si rouge), `safe` ajoute le relecteur à froid.",
            "Engine guard per node: `fast` merges once the proofs are green (full guard by \
             script, an agent only when red), `safe` adds the cold reviewer.",
        ),
    ),
    Setting::new(
        "merge.dependencies",
        Group::Agents,
        Kind::Choice {
            options: &["ask", "auto"],
            default: "ask",
        },
        USER_AND_PROJECT,
        Localized::new("Fusion d'une dépendance", "Merge of a dependency"),
        Localized::new(
            "Une livraison qui ajoute une dépendance : `ask` (défaut) la passe « À toi » même en \
             autopilot, `auto` la fusionne comme les autres.",
            "A delivery that adds a dependency: `ask` (the default) hands it to you even on \
             autopilot, `auto` merges it like the others.",
        ),
    ),
    Setting::new(
        "delivery.heavyCommands",
        Group::Agents,
        Kind::List,
        USER_AND_PROJECT,
        Localized::new("Commandes de builds lourds", "Heavy build commands"),
        Localized::new(
            "Débuts de commande (`cargo test`) qui prennent l'une des deux places de builds              lourds de la machine, toutes sessions confondues ; les autres attendent leur tour.              Par défaut : `cargo build|test|clippy|check|nextest`, `docker build`, `pnpm build`.",
            "Command prefixes (`cargo test`) that take one of the two heavy-build slots of the              machine, all sessions together; the others wait their turn. By default: `cargo \
             build|test|clippy|check|nextest`, `docker build`, `pnpm build`.",
        ),
    ),
    Setting::new(
        "delivery.check",
        Group::Agents,
        Kind::Text { default: None },
        USER_AND_PROJECT,
        Localized::new("Contrôle après fusion", "Check after merge"),
        Localized::new(
            "Commande unique lancée sur la branche principale après la fusion d'un élément ; si \
             elle échoue, la fusion est annulée (revert poussé) et l'élément passe en Bloqué avec \
             la commande en cause. Sans valeur : les commandes `tomorrow.proofs` du projet.",
            "Single command run on the default branch after an item is merged; if it fails, the \
             merge is reverted (revert pushed) and the item goes to Blocked with the failing \
             command. Without a value: the project's `tomorrow.proofs` commands.",
        ),
    ),
    Setting::new(
        "delivery.preview",
        Group::Agents,
        Kind::Text { default: None },
        USER_AND_PROJECT,
        Localized::new("URL de prévisualisation", "Preview URL"),
        Localized::new(
            "URL `http(s)` de la prévisualisation déployée, appelée après la fusion (3 essais, \
             10 s d'écart, réponse 2xx attendue) ; sans réponse, la personne en est prévenue. \
             Sans valeur : rien n'est contrôlé.",
            "`http(s)` URL of the deployed preview, called after the merge (3 tries, 10 s apart, \
             a 2xx answer expected); without one, the person is told. Without a value: nothing is \
             checked.",
        ),
    ),
    Setting::new(
        "tickets.source",
        Group::Agents,
        Kind::Text { default: None },
        USER_AND_PROJECT,
        Localized::new("Source des tickets", "Ticket source"),
        Localized::new(
            "Où l'autopilote prend les tickets du projet : le chemin d'un fichier de backlog, \
             relatif à la racine, ou `github:<owner>/<repo>` pour ses issues. Sans valeur : \
             `docs/backlog.md`.",
            "Where the autopilot takes the tickets of the project: the path of a backlog file, \
             relative to the root, or `github:<owner>/<repo>` for its issues. With no value: \
             `docs/backlog.md`.",
        ),
    ),
    Setting::new(
        "local_model",
        Group::Models,
        Kind::AutoText,
        USER_AND_PROJECT,
        Localized::new("Modèle local recommandé", "Recommended local model"),
        Localized::new(
            "Modèle Ollama proposé par `tmrw doctor` et l'écran d'accueil. `auto` le choisit \
             selon la VRAM, ou la mémoire libre sans GPU.",
            "Ollama model suggested by `tmrw doctor` and the welcome screen. `auto` picks it \
             from the VRAM, or from the free memory without a GPU.",
        ),
    ),
    Setting::new(
        "subagents",
        Group::Agents,
        Kind::AutoInteger { min: 1, max: 64 },
        USER_AND_PROJECT,
        Localized::new("Sous-agents simultanés", "Concurrent subagents"),
        Localized::new(
            "Sous-agents qui tournent en même temps dans une session. `auto` en permet 20 comme \
             Claude Code, moins si la mémoire disponible au-delà de la réserve n'y suffit pas ; \
             `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` l'emporte.",
            "Subagents that run at the same time in a session. `auto` allows 20 as Claude Code \
             does, fewer when the memory available beyond the reserve does not hold them; \
             `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` wins.",
        ),
    ),
    Setting::new(
        "workers",
        Group::Agents,
        Kind::AutoInteger { min: 1, max: 64 },
        USER,
        Localized::new("Threads de travail", "Worker threads"),
        Localized::new(
            "Threads du runtime, partagés par les sessions, les outils et les sous-agents. \
             `auto` : les cœurs, entre 2 et 4. Pris au démarrage.",
            "Threads of the runtime, shared by the sessions, the tools and the subagents. \
             `auto`: the cores, from 2 to 4. Read at startup.",
        ),
    ),
    Setting::new(
        "memory_reserve_mb",
        Group::Agents,
        Kind::AutoInteger {
            min: 128,
            max: 1_048_576,
        },
        USER,
        Localized::new("Réserve mémoire (Mo)", "Memory reserve (MB)"),
        Localized::new(
            "Mémoire laissée au système : les sous-agents n'en consomment pas au-delà, et \
             `tmrw doctor` alerte si la mémoire disponible passe dessous. `auto` : 10 % de la RAM.",
            "Memory left to the system: subagents do not use beyond it, and `tmrw doctor` warns \
             when the available memory falls below it. `auto`: 10% of the RAM.",
        ),
    ),
    Setting::new(
        "cleanupPeriodDays",
        Group::Advanced,
        Kind::Integer {
            min: 1,
            max: 36_500,
            default: 90,
        },
        USER,
        Localized::new("Rétention du journal (jours)", "Journal retention (days)"),
        Localized::new(
            "Les sessions inactives depuis plus longtemps sont supprimées du journal au démarrage, \
             une fois par jour ; leurs coûts restent dans les métriques agrégées. Le \
             `cleanupPeriodDays` des réglages de Claude Code s'applique aussi, celui des réglages \
             managés l'emporte.",
            "Sessions idle for longer are deleted from the journal at startup, once a day; their \
             costs stay in the aggregated metrics. Claude Code's `cleanupPeriodDays` setting \
             applies too, the managed one wins.",
        ),
    ),
    Setting::new(
        "disk_alert_mb",
        Group::Advanced,
        Kind::AutoInteger {
            min: 16,
            max: 10_000_000,
        },
        USER,
        Localized::new("Alerte disque (Mo)", "Disk alert (MB)"),
        Localized::new(
            "Espace libre sous lequel tmrw alerte pour le journal. `auto` : 5 % du disque des \
             données, entre 1 et 5 Gio.",
            "Free space under which tmrw warns about the journal. `auto`: 5% of the data disk, \
             from 1 to 5 GiB.",
        ),
    ),
    Setting::new(
        "workspace",
        Group::Advanced,
        Kind::Text {
            default: Some("~/Workspace"),
        },
        USER,
        Localized::new("Workspace", "Workspace"),
        Localized::new(
            "Dossier racine des projets : les nouveaux y sont créés et clonés, hors groupe, et \
             « Tout le workspace » le vise. `~` désigne le dossier personnel. La variable \
             `TMRW_WORKSPACE` l'emporte.",
            "Root folder of the projects: new ones are created and cloned there, out of a group, \
             and \"All the workspace\" targets it. `~` is the home folder. The variable \
             `TMRW_WORKSPACE` overrides it.",
        ),
    ),
    Setting::new(
        "completeAnswers",
        Group::Advanced,
        Kind::Bool { default: false },
        USER,
        Localized::new("Réponse complète", "Whole answer"),
        Localized::new(
            "Le web montre chaque réponse d'un seul coup, à la fin, au lieu de la faire défiler. \
             À activer quand un proxy retient le flux (la page le propose elle-même quand elle le \
             détecte). Le terminal n'est pas concerné.",
            "The web shows each answer at once, when it ends, instead of letting it scroll. Turn it \
             on when a proxy holds the stream back (the page offers it itself when it detects \
             that). The terminal is not concerned.",
        ),
    ),
    Setting::new(
        "theme",
        Group::Interface,
        Kind::Text {
            default: Some("dark"),
        },
        USER_AND_PROJECT,
        Localized::new("Thème", "Theme"),
        Localized::new(
            "Couleurs du terminal : `auto` (fond du terminal), `dark`, `light`, une variante pour \
             le daltonisme (`-daltonized` : bleu et orange à la place du vert et du rouge), à \
             contraste élevé (`-high-contrast`), ou `custom:<nom>`, un fichier `themes/<nom>.json` \
             (`/theme edit <nom>`). Sans valeur, le `theme` de `~/.claude.json` s'applique, puis \
             `dark`. `/theme` le change.",
            "Terminal colours: `auto` (the terminal's background), `dark`, `light`, a colour-blind \
             variant (`-daltonized`: blue and orange instead of green and red), a high-contrast \
             one (`-high-contrast`), or `custom:<name>`, a file `themes/<name>.json` (`/theme \
             edit <name>`). With no value, the `theme` of `~/.claude.json` applies, then `dark`. \
             `/theme` changes it.",
        ),
    ),
    Setting::new(
        "outputStyle",
        Group::Interface,
        Kind::Text {
            default: Some("default"),
        },
        USER_AND_PROJECT,
        Localized::new("Style de sortie", "Output style"),
        Localized::new(
            "Le style de réponse du modèle : `default`, `Proactive`, `Concise`, `Explanatory`, \
             `Learning`, ou un style de `.claude/output-styles/` ou d'un plugin. `/output-style` \
             le change ; la ligne d'état le reçoit dans `output_style.name`.",
            "How the model answers: `default`, `Proactive`, `Concise`, `Explanatory`, `Learning`, \
             or a style of `.claude/output-styles/` or of a plugin. `/output-style` changes it; \
             the status line gets it in `output_style.name`.",
        ),
    ),
    Setting::new(
        "autoMode.accepted",
        Group::Agents,
        Kind::Bool { default: false },
        USER,
        Localized::new("Mode auto accepté", "Auto mode accepted"),
        Localized::new(
            "L'accord donné une fois au mode auto : Shift+Tab et le web y passent sans redemander. \
             Le classifieur décide des appels qu'aucune règle ne tranche ; une évasion du sandbox \
             reste à la personne.",
            "The accord given once to the auto mode: Shift+Tab and the web go to it without \
             asking again. The classifier decides the calls no rule settles; a sandbox escape \
             stays the person's.",
        ),
    ),
    Setting::new(
        "autoDreamEnabled",
        Group::Agents,
        Kind::Bool { default: false },
        USER,
        Localized::new("Consolidation de la mémoire", "Auto-dream"),
        Localized::new(
            "Consolide la mémoire auto en fond, une fois par jour, et en extrait les tours \
             récents. Éteint par défaut : chaque passage coûte des jetons. La ligne Auto-dream \
             de `/memory` le bascule.",
            "Consolidates the auto memory in the background, once a day, and extracts the memories \
             of the last turns. Off by default: each pass costs tokens. The Auto-dream row of \
             `/memory` toggles it.",
        ),
    ),
    Setting::new(
        "autoUpdatesChannel",
        Group::Advanced,
        Kind::Choice {
            options: &["latest", "stable"],
            default: "latest",
        },
        USER,
        Localized::new("Canal de mise à jour", "Update channel"),
        Localized::new(
            "Le canal que suivent `tmrw update` et le daemon installé : `latest` (dernière \
             release) ou `stable` (dernière release marquée stable).",
            "The channel `tmrw update` and the installed daemon follow: `latest` (newest release) \
             or `stable` (newest release marked stable).",
        ),
    ),
    Setting::new(
        "autoUpdates",
        Group::Advanced,
        Kind::Bool { default: true },
        USER,
        Localized::new("Mises à jour automatiques", "Automatic updates"),
        Localized::new(
            "Le daemon installé vérifie le canal toutes les heures et pose la nouvelle release \
             sans attendre la fin des tours ; les sessions sont reprises par le nouveau daemon. `false` fige la \
             version installée (`tmrw install <version>`), comme `DISABLE_AUTOUPDATER`.",
            "The installed daemon checks the channel every hour and puts the new release in place \
             without waiting for the turns to end; the new daemon adopts the sessions again. `false` freezes the \
             installed version (`tmrw install <version>`), as `DISABLE_AUTOUPDATER` does.",
        ),
    ),
    Setting::new(
        "discordPresence",
        Group::Interface,
        Kind::Text { default: None },
        USER,
        Localized::new("Discord Rich Presence", "Discord Rich Presence"),
        Localized::new(
            "Commande d'un adaptateur externe qui reçoit l'activité de la session (JSON lignes \
             sur stdin : `state`, `project`, `tool`, `since`) et parle à Discord. Éteint sans \
             valeur : aucun client Discord n'est compilé.",
            "Command of an external adapter that gets the activity of the session (JSON lines on \
             stdin: `state`, `project`, `tool`, `since`) and talks to Discord. Off with no value: \
             no Discord client is compiled in.",
        ),
    ),
    Setting::new(
        "editorMode",
        Group::Interface,
        Kind::Choice {
            options: &["normal", "vim"],
            default: "normal",
        },
        USER,
        Localized::new("Mode de saisie", "Editor mode"),
        Localized::new(
            "`vim` : Échap passe la saisie en mode normal de vim (déplacements, suppressions, \
             copier-coller, `v` pour sélectionner). `/vim` le bascule. Sans valeur, le \
             `editorMode` de `~/.claude.json` s'applique.",
            "`vim`: Escape puts the input in vim's normal mode (motions, deletions, yank and \
             put, `v` to select). `/vim` toggles it. With no value, the `editorMode` of \
             `~/.claude.json` applies.",
        ),
    ),
    Setting::new(
        "teammateMode",
        Group::Interface,
        Kind::Choice {
            options: &["auto", "tmux", "in-process"],
            default: "auto",
        },
        USER,
        Localized::new("Affichage des coéquipiers", "Teammate display"),
        Localized::new(
            "`tmux` : un volet par coéquipier ; `in-process` : tous dans la session ; `auto` : \
             tmux quand on est déjà dans tmux, sinon en processus. `--teammate-mode` l'emporte.",
            "`tmux`: one pane per teammate; `in-process`: all inside the session; `auto`: tmux \
             when already inside tmux, else in-process. `--teammate-mode` wins.",
        ),
    ),
    Setting::new(
        "hideVimModeIndicator",
        Group::Interface,
        Kind::Bool { default: false },
        USER_AND_PROJECT,
        Localized::new("Masquer le mode vim", "Hide the vim mode"),
        Localized::new(
            "Pas de `-- INSERT --` sous la saisie en mode vim.",
            "No `-- INSERT --` under the input in vim mode.",
        ),
    ),
    Setting::new(
        "spinnerVerbs",
        Group::Interface,
        Kind::Object,
        USER_AND_PROJECT,
        Localized::new("Verbes du spinner", "Spinner verbs"),
        Localized::new(
            "Verbes d'une attente que rien n'explique, comme Claude Code : `{ \"mode\": \
             \"append\" | \"replace\", \"verbs\": [\"…\"] }`.",
            "Verbs of a wait nothing explains, as in Claude Code: `{ \"mode\": \"append\" | \
             \"replace\", \"verbs\": [\"…\"] }`.",
        ),
    ),
    Setting::new(
        "alwaysThinkingEnabled",
        Group::Models,
        Kind::Bool { default: true },
        USER_AND_PROJECT,
        Localized::new("Réflexion", "Thinking"),
        Localized::new(
            "Le modèle réfléchit avant de répondre ; désactivée, la requête n'en demande pas, \
             comme `alwaysThinkingEnabled: false` de Claude Code.",
            "The model thinks before it answers; off, the request asks for none, as Claude \
             Code's `alwaysThinkingEnabled: false`.",
        ),
    ),
    Setting::new(
        "fastMode",
        Group::Models,
        Kind::Bool { default: false },
        &[ScopeKind::User],
        Localized::new("Mode rapide", "Fast mode"),
        Localized::new(
            "Les sessions démarrent au niveau rapide du fournisseur, comme `/fast on` : sortie \
             plus rapide du même modèle, avec son propre cache.",
            "Sessions start in the provider's fast tier, as `/fast on`: faster output from the \
             same model, with its own cache.",
        ),
    ),
    Setting::new(
        "messageThreads",
        Group::Models,
        Kind::Bool { default: false },
        &[ScopeKind::User],
        Localized::new("Fils de messages", "Message threads"),
        Localized::new(
            "Anthropic : chaque requête n'envoie que les nouveaux messages d'un fil (beta \
             message-threads), avec repli sur l'envoi complet. Sans effet sur une session qui \
             compacte ou vide son contexte côté API. `TMRW_MESSAGE_THREADS=1` l'allume aussi.",
            "Anthropic: each request sends only the new messages of a thread (message-threads \
             beta), falling back to the full send. No effect on a session that compacts or \
             clears its context on the API side. `TMRW_MESSAGE_THREADS=1` turns it on too.",
        ),
    ),
    Setting::new(
        "promptSuggestionEnabled",
        Group::Interface,
        Kind::Bool { default: true },
        USER_AND_PROJECT,
        Localized::new("Suggestion du prochain prompt", "Prompt suggestion"),
        Localized::new(
            "Le petit modèle propose le prochain prompt, Tab l'accepte.",
            "The small model suggests the next prompt; Tab accepts it.",
        ),
    ),
    Setting::new(
        "spinnerTipsEnabled",
        Group::Interface,
        Kind::Bool { default: true },
        USER_AND_PROJECT,
        Localized::new("Astuces", "Tips"),
        Localized::new(
            "Une astuce sur tmrw sous le spinner pendant un tour.",
            "A tip about tmrw under the spinner while a turn runs.",
        ),
    ),
    Setting::new(
        "spinnerTipsOverride",
        Group::Interface,
        Kind::Object,
        USER_AND_PROJECT,
        Localized::new("Astuces personnalisées", "Custom tips"),
        Localized::new(
            "`{ \"tips\": [\"…\"], \"excludeDefault\": true }` : les astuces ajoutées, sans \
             celles de tmrw si `excludeDefault`.",
            "`{ \"tips\": [\"…\"], \"excludeDefault\": true }`: tips added, without tmrw's own \
             with `excludeDefault`.",
        ),
    ),
    Setting::new(
        "tips",
        Group::Interface,
        Kind::Bool { default: true },
        USER,
        Localized::new("Astuce du jour", "Tip of the day"),
        Localized::new(
            "Une ligne par jour au plus, après trois sessions, sur ce que tmrw fait de plus que \
             Claude Code ; le terminal et le web ne répètent jamais la même.",
            "One line a day at most, after three sessions, on what tmrw does beyond Claude Code; \
             the terminal and the web never repeat one.",
        ),
    ),
    Setting::new(
        "prefersReducedMotion",
        Group::Interface,
        Kind::Bool { default: false },
        USER_AND_PROJECT,
        Localized::new("Sans animation", "Reduced motion"),
        Localized::new(
            "Le spinner reste immobile. `CLAUDE_CODE_ACCESSIBILITY=1` y ajoute un rendu plat \
             pour lecteur d'écran.",
            "The spinner stays still. `CLAUDE_CODE_ACCESSIBILITY=1` adds a flat rendering for \
             screen readers.",
        ),
    ),
    Setting::new(
        "showThinkingSummaries",
        Group::Interface,
        Kind::Bool { default: false },
        USER_AND_PROJECT,
        Localized::new("Résumés de réflexion", "Thinking summaries"),
        Localized::new(
            "Une réflexion repliée montre son résumé au lieu de sa taille ; le résumé n'est \
             demandé aux API qu'avec ce réglage.",
            "A folded thought shows its summary instead of its size; the summary is asked of the \
             APIs only with this setting.",
        ),
    ),
    Setting::new(
        "axScreenReader",
        Group::Interface,
        Kind::Bool { default: false },
        USER_AND_PROJECT,
        Localized::new("Mode lecteur d'écran", "Screen reader mode"),
        Localized::new(
            "Rendu plat pour lecteur d'écran : mots simples, aucun signe qui tourne.",
            "Flat rendering for screen readers: plain words, no sign that turns.",
        ),
    ),
    Setting::new(
        "voiceEnabled",
        Group::Interface,
        Kind::Bool { default: false },
        USER,
        Localized::new("Dictée vocale", "Voice dictation"),
        Localized::new(
            "Active la dictée (`/voice`, touche `voice:pushToTalk`).",
            "Turns the dictation on (`/voice`, `voice:pushToTalk` key).",
        ),
    ),
    Setting::new(
        "voice",
        Group::Interface,
        Kind::Section,
        USER,
        Localized::new("Réglages de la dictée", "Dictation settings"),
        Localized::new(
            "`mode` (`hold` : maintenir la touche, ou `tap`), `autoSubmit` (envoyer le texte \
             transcrit) et `command` : commande shell qui lit le WAV sur son entrée et écrit le \
             texte, par exemple `whisper-cli -f - -nt`. La capture passe par `arecord` ou \
             `pw-record`.",
            "`mode` (`hold`: hold the key, or `tap`), `autoSubmit` (send the transcribed text) \
             and `command`: a shell command that reads the WAV on its input and prints the text, \
             for example `whisper-cli -f - -nt`. Capture goes through `arecord` or `pw-record`.",
        ),
    ),
    Setting::new(
        "syntaxHighlightingDisabled",
        Group::Interface,
        Kind::Bool { default: false },
        USER_AND_PROJECT,
        Localized::new("Code sans couleurs", "No syntax highlighting"),
        Localized::new(
            "Le code des réponses et des modifications reste sans couleurs. Ctrl+T dans `/theme` le bascule.",
            "The code of answers and edits stays uncoloured. Ctrl+T in `/theme` toggles it.",
        ),
    ),
    Setting::new(
        "scrollSpeed",
        Group::Interface,
        Kind::Integer {
            min: 1,
            max: 20,
            default: 3,
        },
        USER,
        Localized::new("Vitesse de défilement", "Scroll speed"),
        Localized::new(
            "Lignes qu'un cran de la molette fait défiler. `/scroll-speed` la change.",
            "Lines a notch of the mouse wheel scrolls. `/scroll-speed` changes it.",
        ),
    ),
    Setting::new(
        "lang",
        Group::Interface,
        Kind::Choice {
            options: &["auto", "en", "fr"],
            default: "auto",
        },
        USER_AND_PROJECT,
        Localized::new("Langue", "Language"),
        Localized::new(
            "Langue de l'écran et des commandes de tmrw : `auto` suit la locale du système \
             (français pour `fr`, anglais sinon), `en` ou `fr` la force. Le `language` de Claude \
             Code règle celle des réponses. Pris en compte au prochain démarrage.",
            "Language of tmrw's screen and commands: `auto` follows the system locale (French for \
             `fr`, English otherwise), `en` or `fr` forces it. Claude Code's `language` sets the \
             one of the answers. Read at the next start.",
        ),
    ),
    Setting::new(
        "statusLine",
        Group::Interface,
        Kind::Object,
        USER_AND_PROJECT,
        Localized::new("Ligne de statut", "Status line"),
        Localized::new(
            "Commande de la ligne de statut, au format de Claude Code : `{ \"type\": \"command\", \
             \"command\": \"~/bin/statusline.sh\" }`. Elle reçoit le JSON de la session sur \
             stdin ; sa première ligne s'affiche. Elle l'emporte sur le `statusLine` des \
             réglages de Claude Code. Sans valeur : modèle, mode de permission, contexte utilisé.",
            "Status line command, in Claude Code's format: `{ \"type\": \"command\", \"command\": \
             \"~/bin/statusline.sh\" }`. It gets the session's JSON on stdin; its first line is \
             shown. It overrides the `statusLine` of Claude Code's settings. With no value: model, \
             permission mode, context used.",
        ),
    ),
    Setting::new(
        "keybindings",
        Group::Interface,
        Kind::Object,
        USER_AND_PROJECT,
        Localized::new("Raccourcis clavier", "Key bindings"),
        Localized::new(
            "Touche → action, par exemple `{ \"ctrl+e\": \"chat:lineEnd\", \"ctrl+d\": null }` \
             (`null` libère la touche). Mêmes noms d'actions que le `keybindings.json` de Claude \
             Code, qui est lu aussi ; ces réglages l'emportent. Pris en compte au prochain \
             démarrage.",
            "Key → action, for example `{ \"ctrl+e\": \"chat:lineEnd\", \"ctrl+d\": null }` \
             (`null` frees the key). Same action names as Claude Code's `keybindings.json`, which \
             is read too; these settings override it. Read at the next start.",
        ),
    ),
    Setting::new(
        "channels",
        Group::Interface,
        Kind::Section,
        USER,
        Localized::new("Canaux du daemon", "Daemon channels"),
        Localized::new(
            "`servers` : serveurs MCP de canal lancés par le daemon, qui y envoie les décisions de \
             l'inbox (`tomorrow/decision`) et les notifications. `webhooks` : `[{url, events}]`, \
             `${ENV}` permis dans l'URL. `notify` : `immediate`, `grouped` (défaut : au plus un groupe par heure) ou \
             `never`. `quietHours` : `{from, to}` en HH:MM (22:00 → 08:00 par défaut), `false` \
             pour aucune. `telegram` : `{token, chat, summaryAt}` (passerelle Telegram : cartes de décision \
             avec OK / Autre choix / Plus tard, résumé du soir à `summaryAt`, 18:00 par défaut, `false` \
             pour aucun). Utilisateur seulement.",
            "`servers`: channel MCP servers the daemon launches and sends the decisions of the \
             inbox (`tomorrow/decision`) and the notifications to. `webhooks`: `[{url, events}]`, \
             `${ENV}` allowed in the URL. `notify`: `immediate`, `grouped` (default: at most one group an hour) or \
             `never`. `quietHours`: `{from, to}` as HH:MM (22:00 → 08:00 by default), `false` for \
             none. `telegram`: `{token, chat, summaryAt}` (Telegram gateway: decision cards with OK / Other \
             choice / Later, the evening summary at `summaryAt`, 18:00 by default, `false` for none). \
             User only.",
        ),
    ),
    Setting::new(
        "channels.quietHours",
        Group::Interface,
        Kind::Bool { default: true },
        USER,
        Localized::new("Heures calmes", "Quiet hours"),
        Localized::new(
            "Aucune notification de 22:00 à 08:00 ; ce qui attend part au matin. `false` les coupe. Pour d'autres heures, écris `{from, to}` en HH:MM dans le fichier.",
            "No notification from 22:00 to 08:00; what waits goes out in the morning. `false` turns them off. For other hours, write `{from, to}` as HH:MM in the file.",
        ),
    ),
    Setting::new(
        "notifications.push.question",
        Group::Interface,
        Kind::Bool { default: true },
        USER,
        Localized::new("Web Push : questions", "Web Push: questions"),
        Localized::new(
            "Une question du modèle attend une réponse ; « Recommandation » la donne depuis la notification. Notification Web Push aux appareils appairés abonnés ; `false` la coupe.",
            "A question of the model waits for an answer; « Recommendation » gives it from the notification. Web Push notification to the subscribed paired devices; `false` turns it off.",
        ),
    ),
    Setting::new(
        "notifications.push.permission",
        Group::Interface,
        Kind::Bool { default: true },
        USER,
        Localized::new("Web Push : permissions", "Web Push: permissions"),
        Localized::new(
            "Un appel d'outil attend une permission ; « Approuver » ou « Refuser » depuis la notification. Notification Web Push aux appareils appairés abonnés ; `false` la coupe.",
            "A tool call waits for a permission; « Approve » or « Deny » from the notification. Web Push notification to the subscribed paired devices; `false` turns it off.",
        ),
    ),
    Setting::new(
        "notifications.push.progress",
        Group::Interface,
        Kind::Bool { default: true },
        USER,
        Localized::new("Web Push : état poussé", "Web Push: pushed state"),
        Localized::new(
            "L'état poussé du travail autonome (fait, en cours, suivant). Notification Web Push aux appareils appairés abonnés ; `false` la coupe.",
            "The pushed state of autonomous work (done, in progress, next). Web Push notification to the subscribed paired devices; `false` turns it off.",
        ),
    ),
    Setting::new(
        "notifications.push.failure",
        Group::Interface,
        Kind::Bool { default: true },
        USER,
        Localized::new("Web Push : échecs", "Web Push: failures"),
        Localized::new(
            "Une session échoue. Notification Web Push aux appareils appairés abonnés ; `false` la coupe.",
            "A session fails. Web Push notification to the subscribed paired devices; `false` turns it off.",
        ),
    ),
    Setting::new(
        "notifications.push.batch",
        Group::Interface,
        Kind::Bool { default: true },
        USER,
        Localized::new("Web Push : fin de lot", "Web Push: end of batch"),
        Localized::new(
            "Une session termine son lot. Notification Web Push aux appareils appairés abonnés ; `false` la coupe.",
            "A session finishes its batch. Web Push notification to the subscribed paired devices; `false` turns it off.",
        ),
    ),
    Setting::new(
        "web",
        Group::Interface,
        Kind::Section,
        USER,
        Localized::new("Client web", "Web client"),
        Localized::new(
            "Serveur web du daemon, sur 127.0.0.1 seulement. `port` (7420 par défaut) reste fixe \
             pour garder l'origine de la PWA et de ses cookies ; `allowedHosts` ajoute des noms \
             d'hôte admis en plus de `localhost` et `127.0.0.1`, comme le nom Tailscale de la \
             machine. Utilisateur seulement : un dépôt ne l'ouvre jamais.",
            "Web server of the daemon, on 127.0.0.1 only. `port` (7420 by default) stays fixed to \
             keep the origin of the PWA and of its cookies; `allowedHosts` admits host names \
             besides `localhost` and `127.0.0.1`, such as the Tailscale name of the machine. User \
             only: a repository never opens it.",
        ),
    ),
];

/// The list of the settings.
#[derive(Debug, Clone, Copy)]
pub struct Schema {
    settings: &'static [Setting],
}

impl Schema {
    /// The settings tmrw reads.
    pub fn builtin() -> Self {
        Self {
            settings: &SETTINGS,
        }
    }

    pub const fn new(settings: &'static [Setting]) -> Self {
        Self { settings }
    }

    pub fn get(&self, key: &str) -> Option<&'static Setting> {
        self.settings.iter().find(|setting| setting.key == key)
    }

    pub fn iter(&self) -> impl Iterator<Item = &'static Setting> {
        self.settings.iter()
    }

    /// The settings by group, in the order of [`Group::ALL`]; a group with none is left out.
    pub fn grouped(&self) -> Vec<(Group, Vec<&'static Setting>)> {
        Group::ALL
            .into_iter()
            .map(|group| {
                let members = self.iter().filter(|setting| setting.group == group);
                (group, members.collect::<Vec<_>>())
            })
            .filter(|(_, members)| !members.is_empty())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn setting(key: &str) -> &'static Setting {
        Schema::builtin().get(key).unwrap()
    }

    #[test]
    fn a_text_must_not_be_empty() {
        let account = setting("account");
        assert_eq!(account.parse("max").unwrap(), json!("max"));
        assert!(account.parse("").is_err());
        assert!(account.accept(&json!(3)).is_err());
    }

    #[test]
    fn the_delivery_check_and_preview_are_texts_empty_by_default() {
        for key in ["delivery.check", "delivery.preview"] {
            let found = setting(key);
            assert!(found.parse("").is_err());
            assert!(found.scopes.contains(&ScopeKind::Project));
        }
        assert_eq!(
            setting("delivery.check").parse("cargo check").unwrap(),
            json!("cargo check")
        );
    }

    #[test]
    fn the_source_of_tickets_is_a_path_or_a_github_repository() {
        let source = setting("tickets.source");
        assert_eq!(
            source.parse("github:me/project").unwrap(),
            json!("github:me/project")
        );
        assert!(source.parse("").is_err());
        assert!(source.scopes.contains(&ScopeKind::Project));
    }

    #[test]
    fn a_table_is_an_object_of_objects() {
        let endpoints = setting("endpoints");
        assert_eq!(
            endpoints
                .parse(r#"{"a": {"base_url": "http://x"}}"#)
                .unwrap(),
            json!({ "a": { "base_url": "http://x" } })
        );
        assert!(endpoints.parse(r#"{"a": 1}"#).is_err());
        assert!(endpoints.parse("[]").is_err());
        assert!(endpoints.parse("nope").is_err());
    }

    #[test]
    fn executors_and_the_router_are_settings() {
        let executors = setting("executors");
        assert_eq!(
            executors
                .parse(r#"{"codex": {"command": "codex-acp"}}"#)
                .unwrap(),
            json!({ "codex": { "command": "codex-acp" } })
        );
        assert!(executors.parse(r#"{"codex": 1}"#).is_err());
        assert_eq!(setting("router.mode").parse("on").unwrap(), json!("on"));
        assert!(setting("router.mode").parse("maybe").is_err());
    }

    #[test]
    fn the_skill_router_threshold_is_a_number() {
        let threshold = setting("skillRouter.threshold");
        assert_eq!(threshold.parse("5").unwrap(), json!(5));
        assert_eq!(threshold.parse("6.5").unwrap(), json!(6.5));
        assert!(threshold.parse("high").is_err());
        assert!(threshold.parse("-1").is_err());
    }

    #[test]
    fn a_section_takes_values_that_are_not_objects_and_merges_down_to_its_leaves() {
        let context = setting("context");
        assert_eq!(
            context
                .parse(r#"{"autocompact": true, "tool_output": {"budget_tokens": 1}}"#)
                .unwrap(),
            json!({ "autocompact": true, "tool_output": { "budget_tokens": 1 } })
        );
        assert!(context.parse("[]").is_err());
        assert!(context.parse("true").is_err());
        assert_eq!(context.default_value(), None);

        let user = json!({ "autocompact": false, "margin": 2,
            "prices": { "read": 0.2, "ttl_secs": 3600 } });
        let project = json!({ "autocompact": 150000, "prices": { "read": 0.1 } });
        let (merged, from) = context.combine([Some(&user), None, Some(&project)]);
        assert_eq!(
            merged,
            Some(json!({ "autocompact": 150000, "margin": 2,
                "prices": { "read": 0.1, "ttl_secs": 3600 } }))
        );
        assert_eq!(from, [0, 2]);
    }

    const KINDS: [Setting; 3] = [
        Setting::new(
            "level",
            Group::Models,
            Kind::Integer {
                min: 1,
                max: 5,
                default: 3,
            },
            &[ScopeKind::User, ScopeKind::Project, ScopeKind::Objective],
            Localized::new("Niveau", "Level"),
            Localized::new("", ""),
        ),
        Setting::new(
            "on",
            Group::Models,
            Kind::Bool { default: false },
            USER_AND_PROJECT,
            Localized::new("Actif", "On"),
            Localized::new("", ""),
        ),
        Setting::new(
            "mode",
            Group::Models,
            Kind::Choice {
                options: &["fast", "slow"],
                default: "fast",
            },
            USER_AND_PROJECT,
            Localized::new("Mode", "Mode"),
            Localized::new("", ""),
        ),
    ];

    #[test]
    fn numbers_booleans_and_choices_are_checked_against_their_bounds() {
        let schema = Schema::new(&KINDS);
        let level = schema.get("level").unwrap();
        assert_eq!(level.parse("5").unwrap(), json!(5));
        assert!(level.parse("6").is_err());
        assert!(level.parse("0").is_err());
        assert!(level.parse("2.5").is_err());
        assert!(level.parse("three").is_err());
        assert_eq!(level.default_value(), Some(json!(3)));

        let on = schema.get("on").unwrap();
        assert_eq!(on.parse("true").unwrap(), json!(true));
        assert!(on.parse("yes").is_err());

        let mode = schema.get("mode").unwrap();
        assert_eq!(mode.parse("slow").unwrap(), json!("slow"));
        let error = mode.parse("medium").unwrap_err().to_string();
        assert!(error.contains("fast, slow"), "{error}");
    }

    #[test]
    fn the_theme_is_a_name_and_the_status_line_and_key_bindings_are_objects() {
        let theme = setting("theme");
        assert_eq!(theme.default_value(), Some(json!("dark")));
        assert_eq!(theme.parse("light").unwrap(), json!("light"));
        assert_eq!(theme.parse("custom:neon").unwrap(), json!("custom:neon"));

        for key in ["statusLine", "keybindings"] {
            let object = setting(key);
            assert_eq!(object.group(), Group::Interface);
            assert_eq!(object.default_value(), None);
            assert_eq!(
                object.parse(r#"{"ctrl+e": null}"#).unwrap(),
                json!({ "ctrl+e": null })
            );
            assert!(object.parse(r#"["a"]"#).is_err());
            assert!(object.parse("nope").is_err());
        }
        assert_eq!(
            setting("statusLine").combine([
                Some(&json!({ "command": "a", "padding": 1 })),
                Some(&json!({ "command": "b" })),
            ]),
            (Some(json!({ "command": "b" })), vec![1]),
            "the more specific scope replaces the object whole"
        );
    }

    #[test]
    fn scopes_are_parsed_shown_and_checked_against_the_setting() {
        assert_eq!("user".parse::<Scope>(), Ok(Scope::User));
        assert_eq!("project".parse::<Scope>(), Ok(Scope::Project));
        let objective = "objective:42".parse::<Scope>().unwrap();
        assert_eq!(objective, Scope::Objective("42".into()));
        assert_eq!(objective.to_string(), "objective:42");
        assert!("objective:".parse::<Scope>().is_err());
        assert!("global".parse::<Scope>().is_err());

        assert!(setting("account").allows(&Scope::Project));
        assert!(!setting("account").allows(&objective));
    }

    #[test]
    fn the_settings_are_grouped_and_labelled_in_both_languages() {
        let grouped = Schema::builtin().grouped();
        assert_eq!(grouped[0].0, Group::Accounts);
        assert_eq!(grouped[0].1[0].key(), "account");
        assert_eq!(setting("account").label(Lang::Fr), "Compte par défaut");
        assert_eq!(setting("account").label(Lang::En), "Default account");
        assert_eq!(Group::Accounts.name(Lang::Fr), "Comptes et bascule");
    }

    #[test]
    fn the_language_follows_the_first_locale_variable_set() {
        let with = |vars: &'static [(&str, &str)]| {
            Lang::detect(|name| {
                vars.iter()
                    .find(|(var, _)| *var == name)
                    .map(|(_, value)| (*value).to_owned())
            })
        };
        assert_eq!(with(&[("LANG", "fr_FR.UTF-8")]), Lang::Fr);
        assert_eq!(with(&[("LANG", "en_US.UTF-8")]), Lang::En);
        assert_eq!(with(&[("LC_ALL", "en_US"), ("LANG", "fr_FR")]), Lang::En);
        assert_eq!(with(&[("LC_ALL", ""), ("LANG", "fr_FR")]), Lang::Fr);
        assert_eq!(with(&[]), Lang::En);
    }

    #[test]
    fn the_lang_setting_forces_the_language_and_auto_follows_the_locale() {
        let french = |name: &str| (name == "LANG").then(|| "fr_FR.UTF-8".to_owned());
        assert_eq!(Lang::chosen(Some("en"), french), Lang::En);
        assert_eq!(Lang::chosen(Some("fr"), |_| None), Lang::Fr);
        assert_eq!(Lang::chosen(Some("auto"), french), Lang::Fr);
        assert_eq!(Lang::chosen(None, |_| None), Lang::En);
        assert!(setting("lang").parse("de").is_err());
    }

    #[test]
    fn a_text_fills_its_places_in_order() {
        let text = Localized::new("{} pose {} questions", "{} asks {} questions");
        assert_eq!(
            text.fill(Lang::En, &[&"tests", &2]),
            "tests asks 2 questions"
        );
        assert_eq!(text.fill(Lang::Fr, &[&"tests"]), "tests pose {} questions");
    }
}

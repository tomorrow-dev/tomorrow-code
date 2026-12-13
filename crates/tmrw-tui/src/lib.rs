//! The terminal client: a full-screen conversation over the core's events.
//!
//! [`App`] is the model (what is shown, what is typed), [`controller`] turns keys into
//! [`Action`]s on it, [`view`] draws it, and [`run`] joins them to the terminal and the core.
//! Only `terminal` and `run` touch the terminal; the rest is tested without one.

mod agents_panel;
mod agents_view;
mod app;
mod attention;
mod autonomy_panel;
mod board;
mod away;
mod cache;
mod code_mode;
mod composer;
mod config_panel;
mod context_page;
mod controller;
mod conversation;
mod editor;
mod export;
mod files;
mod first_run;
mod fuzzy;
mod host;
mod images;
mod inquiry;
mod interrupted;
mod keymap;
mod links;
mod login;
mod markdown;
mod mcp;
mod memory_panel;
mod mentions;
mod mode;
mod narration;
mod onboarding;
mod pager;
mod palette;
mod permission;
mod permissions_panel;
mod picker;
mod release_notes;
mod resume_point;
mod review;
mod rewrite;
mod run;
mod selection;
mod shell;
mod side_panel;
mod skills;
mod skills_panel;
mod slash;
mod snapshots;
mod spinner;
mod statusline;
mod suggest;
mod syntax;
mod tasks;
mod terminal;
mod terminal_setup;
mod theme;
mod transcript;
mod trust;
mod view;
mod viewport;
mod vim;
mod voice;
mod welcome_panel;
mod words;
mod wordwise;
mod wrap;

pub use agents_panel::{AgentDraft, AgentRow, AgentSource};
pub use agents_view::{AgentCard, AgentsAction, AgentsHost, AgentsView, PlannedCard, run_agents};
pub use app::{Action, App, Header, Hint, Update};
pub use attention::NotifChannel;
pub use board::Card as BoardCard;
pub use autonomy_panel::{AutonomyDialog, Cause, EngineState, SettingRow, Source};
pub use code_mode::{CodeModeAnswer, ask_code_mode};
pub use conversation::Level;
pub use files::FileIndex;
pub use first_run::{AUTONOMY, FirstAnswer, FirstRunHost, FirstStep, ask_first_run};
pub use host::{
    AUTO_MODEL, Accounting, Discovery, Exit, ExternalEntry, ExternalTurn, FramingQuestion, Goal,
    Leaving, Opened, PastPrompt, Pilot, PilotWatch, ProjectOffer, ServiceOffer, SessionEntry, SessionHost,
    Standing, Switch, Wakeups,
};
pub use inquiry::{Form, Input, Page, Reviewed, Sent, TabLabel};
pub use keymap::Keymap;
pub use login::Login;
pub use mcp::McpServers;
pub use memory_panel::{AutoDreamRow, AutoMemoryToggle, MemoryDialog, MemoryRow};
pub use onboarding::{Detected, Onboarding};
pub use permission::{
    CallChoice, Choice, Cycle, Decision, DelegateChoice, Dialog, EnterChoice, PermissionControl,
    PlanChoice,
};
pub use permissions_panel::{BlockedCall, PermissionsDialog, RuleKind, RuleRow, RuleWhere};
pub use release_notes::ReleaseNotes;
pub use run::run;
pub use shell::{Shell, ShellOutput};
pub use skills::{Expanded, MenuCommand, Origin, Shown, SkillRow, SlashCommands};
pub use spinner::Spinner;
pub use statusline::StatusCommand;
pub use syntax::disabled_by_env as syntax_disabled_by_env;
pub use terminal::disable_alternate_screen;
pub use theme::{Theme, custom_file};
pub use trust::{TrustAnswer, TrustChange, TrustGroup, TrustItem, TrustPrompt, ask_trust};
pub use view::render;
pub use voice::{Mode as VoiceMode, VoiceSettings};

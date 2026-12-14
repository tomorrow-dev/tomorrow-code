//! The model each role of the engine runs on: the executor (Implement, Fix) on Opus at high
//! effort, the short phases (the plan, the review, the show of the result, the supervision, the
//! cold judge) on the light model, Sonnet, and the strong model for an executor that failed twice.
//! `lightModel` set to the executor model runs every phase on it again, and an executor on another
//! provider than Claude runs them on its own model: the light model is a Claude one.

/// The model of the executor when the settings name none: the phases that write the code.
pub const BUILD_MODEL: &str = "claude-opus-5-5";

/// The model of the short phases when the settings name none (`lightModel`): they read and judge,
/// they do not write the code, and they cost about a third of the build model per call.
pub const LIGHT_MODEL: &str = "claude-sonnet-5-5";

/// Failed attempts of a node after which its executor moves to the strong model.
pub const FAILURES_BEFORE_STRONG: u32 = 2;

/// What a session of the engine does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Planner,
    Executor,
    Reviewer,
    Closing,
    /// The phase that launches the app and captures what the item changed.
    Show,
}

/// A model and the effort it runs at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelTier {
    pub model: String,
    pub effort: &'static str,
}

/// The models of the roles, from the settings (`executorModel`, `strongModel`).
#[derive(Debug, Clone)]
pub struct RoleModels {
    executor: String,
    strong: String,
    light: String,
    promoted: bool,
}

impl Default for RoleModels {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl RoleModels {
    pub fn new(executor: Option<&str>, strong: Option<&str>) -> Self {
        Self {
            executor: executor.unwrap_or(BUILD_MODEL).into(),
            strong: strong.unwrap_or("opus").into(),
            light: LIGHT_MODEL.into(),
            promoted: false,
        }
    }

    /// These models, with `light` for the short phases when the settings name one.
    #[must_use]
    pub fn with_light(mut self, light: Option<&str>) -> Self {
        if let Some(light) = light {
            self.light = light.into();
        }
        self
    }

    /// These models, with the ones a project names for itself where it does.
    #[must_use]
    pub fn overridden(&self, executor: Option<&str>, strong: Option<&str>) -> Self {
        Self {
            executor: executor.map_or_else(|| self.executor.clone(), Into::into),
            strong: strong.map_or_else(|| self.strong.clone(), Into::into),
            light: self.light.clone(),
            promoted: self.promoted,
        }
    }

    /// Whether the executor starts on the strong model, because the medium one rarely passes at
    /// the first try (read from the productivity journal).
    pub fn promote_executor(&mut self, promoted: bool) {
        self.promoted = promoted;
    }

    /// The model of the executor before any failure: the executor model the person chose.
    pub fn executor_model(&self) -> &str {
        &self.executor
    }

    /// The model and effort of `role`; `failures` is how many attempts of the node failed.
    pub fn tier(&self, role: Role, failures: u32) -> ModelTier {
        match role {
            Role::Executor if failures < FAILURES_BEFORE_STRONG && !self.promoted => ModelTier {
                model: self.executor.clone(),
                effort: "high",
            },
            Role::Executor => ModelTier {
                model: self.strong.clone(),
                effort: "high",
            },
            Role::Planner | Role::Reviewer | Role::Closing => ModelTier {
                model: self.light(),
                effort: "medium",
            },
            Role::Show => ModelTier {
                model: self.light(),
                effort: "low",
            },
        }
    }

    /// The model of the short phases: the light model when it is another Claude model than the
    /// executor's, else the executor's own, so an executor on OpenAI or Gemini stays on its
    /// provider.
    fn light(&self) -> String {
        let executor = tmrw_provider::ClaudeModel::alias(&self.executor).unwrap_or(&self.executor);
        crate::steering::other_claude_model(executor, &self.light)
            .unwrap_or_else(|| self.executor.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_name_the_models_and_two_failures_move_the_executor_up() {
        let models = RoleModels::new(Some("haiku"), Some("sonnet"));
        assert_eq!(models.tier(Role::Executor, 0).model, "haiku");
        assert_eq!(models.tier(Role::Executor, 1).model, "haiku");
        assert_eq!(models.tier(Role::Executor, 2).model, "sonnet");
        assert_eq!(models.tier(Role::Planner, 0).model, LIGHT_MODEL);
        assert_eq!(
            RoleModels::default().tier(Role::Executor, 0).model,
            BUILD_MODEL
        );
        let own = RoleModels::default().overridden(Some("haiku"), Some("haiku"));
        assert_eq!(own.tier(Role::Executor, 5).model, "haiku");
        let mut models = RoleModels::default();
        models.promote_executor(true);
        assert_eq!(models.tier(Role::Executor, 0).model, "opus");
        assert_eq!(models.executor_model(), BUILD_MODEL);
    }

    #[test]
    fn the_build_phases_run_on_opus_high_and_the_short_ones_on_sonnet_unless_set_back() {
        let models = RoleModels::default();
        let build = models.tier(Role::Executor, 0);
        assert_eq!(
            (build.model.as_str(), build.effort),
            ("claude-opus-5-5", "high")
        );
        for role in [Role::Planner, Role::Reviewer, Role::Closing, Role::Show] {
            let tier = models.tier(role, 0);
            assert_eq!(tier.model, "claude-sonnet-5-5", "{role:?}");
            assert_ne!(tier.effort, "high", "{role:?}");
        }
        assert_eq!(models.tier(Role::Show, 0).effort, "low");
        // `lightModel` set to the build model runs every phase on it, as before.
        let back = RoleModels::default().with_light(Some("claude-opus-5-5"));
        for role in [Role::Planner, Role::Reviewer, Role::Closing, Role::Show] {
            assert_eq!(back.tier(role, 0).model, "claude-opus-5-5", "{role:?}");
        }
    }

    #[test]
    fn an_executor_on_another_provider_runs_the_short_phases_on_its_own_model() {
        for executor in ["gpt-6", "gemini-3-pro"] {
            let models = RoleModels::new(Some(executor), None).with_light(Some("haiku"));
            for role in [Role::Planner, Role::Reviewer, Role::Closing, Role::Show] {
                assert_eq!(models.tier(role, 0).model, executor, "{role:?}");
            }
            assert_eq!(
                RoleModels::new(Some(executor), None)
                    .tier(Role::Reviewer, 0)
                    .model,
                executor
            );
        }
        let alias = RoleModels::new(Some("opus"), None);
        assert_eq!(alias.tier(Role::Planner, 0).model, LIGHT_MODEL);
    }
}

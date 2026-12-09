//! The model each role of the engine runs on: a medium executor at low effort, the strong model
//! for the planner, the reviewer and the closings, and for an executor that failed twice.

/// Failed attempts of a node after which its executor moves to the strong model.
pub const FAILURES_BEFORE_STRONG: u32 = 2;

/// What a session of the engine does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Planner,
    Executor,
    Reviewer,
    Closing,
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
            executor: executor.unwrap_or("sonnet").into(),
            strong: strong.unwrap_or("opus").into(),
            promoted: false,
        }
    }

    /// These models, with the ones a project names for itself where it does.
    #[must_use]
    pub fn overridden(&self, executor: Option<&str>, strong: Option<&str>) -> Self {
        Self {
            executor: executor.map_or_else(|| self.executor.clone(), Into::into),
            strong: strong.map_or_else(|| self.strong.clone(), Into::into),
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
                effort: "low",
            },
            Role::Executor => ModelTier {
                model: self.strong.clone(),
                effort: "medium",
            },
            Role::Planner | Role::Reviewer | Role::Closing => ModelTier {
                model: self.strong.clone(),
                effort: "high",
            },
        }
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
        assert_eq!(models.tier(Role::Planner, 0).model, "sonnet");
        assert_eq!(
            RoleModels::default().tier(Role::Executor, 0).model,
            "sonnet"
        );
        let own = RoleModels::default().overridden(Some("haiku"), Some("haiku"));
        assert_eq!(own.tier(Role::Planner, 0).model, "haiku");
        assert_eq!(own.tier(Role::Executor, 5).model, "haiku");
        assert_eq!(
            RoleModels::default()
                .overridden(None, None)
                .tier(Role::Planner, 0)
                .model,
            "opus"
        );
        let mut models = RoleModels::default();
        models.promote_executor(true);
        assert_eq!(models.tier(Role::Executor, 0).model, "opus");
        assert_eq!(models.executor_model(), "sonnet");
    }
}

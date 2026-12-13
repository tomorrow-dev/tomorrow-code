//! The git worktrees of the subagents whose definition or call says `isolation: "worktree"`, as
//! Claude Code 2.1.330 makes them: `agent-<agentId>` under `.tmrw/worktrees/` of the
//! repository, on the branch `worktree-agent-<agentId>`, from `origin/HEAD` when the repository
//! has it, else from `HEAD`. The [`Worktrees`] service makes and removes them (hooks, base ref,
//! sparse paths, warm pool). At the end of its task, a worktree the agent changed nothing in goes
//! with its branch; one it changed stays, and its report names it.
//!
//! The subagent's Bash commands, its sandbox, its file tools and its permissions work in the
//! worktree (see [`Permissions::enter_worktree`]). Only a repository whose root lies inside the
//! launch directory gets one: the subagent never writes outside the folder the session was
//! launched in. Nothing is read from the worktree: the settings, hooks and instructions stay
//! those of the launch.
//!
//! The workspace is chosen by [`Choice`] (ADR 0021), only when `worktree.tomorrowSource: true` is
//! set (on by default; `false` gives every isolated agent a git worktree as above). Where the
//! machine supports Tomorrow Source, the agent then gets a workspace instead: an overlay mounted in a namespace of its own, at the same
//! path for every agent, where a server started inside it runs the agent's Bash, Read, Edit,
//! Write, Glob and Grep ([`super::workspace_tools`]). The permissions take its path as it is; when
//! the sandbox is on, the Bash commands run under bwrap and seccomp inside the workspace and go out
//! through the host's proxy, which asks the same gate. When the agent ends its turn, a workspace it changed is
//! integrated by `tsrc integrate` ([`AgentWorktrees::integrate`]); what stops it (uncommitted
//! files, a conflict, a red verification) goes back to the same agent for another turn. At the
//! end of the task, the server stops and the workspace goes when it is integrated or unchanged;
//! one that could not be integrated stays, and its report names where. On a machine without Tomorrow Source, the first isolated agent of a session says why,
//! once, in a greyed line ([`tmrw_core::report_workspace_fallback`]).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tmrw_sandbox::Worktree;
use tmrw_tools::KeptWorktree;
use tmrw_workspace::{Choice, Spec, ToolServer, Workspace};
use tmrw_worktree::{Made, Request, WorktreeSettings, Worktrees};

pub(super) use tmrw_worktree::git;

use super::permissions::Permissions;
use super::workspace_tools::WorkspaceServers;

/// The kind of workspace of this machine. Probing it forks once, so the answer is kept for the
/// process.
async fn choice() -> &'static Choice {
    static CHOICE: tokio::sync::OnceCell<Choice> = tokio::sync::OnceCell::const_new();
    CHOICE
        .get_or_init(|| async {
            tokio::task::spawn_blocking(Choice::detect)
                .await
                .unwrap_or_else(|_| Choice::detect())
        })
        .await
}

/// Why this machine cannot have Tomorrow Source workspaces, if it cannot.
async fn fallback_reason() -> Option<&'static str> {
    choice().await.fallback()
}

/// The Tomorrow Source workspace of one subagent, and the server of its tools inside it.
struct AgentWorkspace {
    workspace: Box<dyn Workspace>,
    server: Arc<ToolServer>,
    /// Its work is in the target branch: nothing is lost when it goes.
    integrated: bool,
}

impl AgentWorkspace {
    /// Stops the server, then removes the workspace when its work is integrated or the agent
    /// changed nothing; else keeps it and says where it is.
    async fn finish(self) -> Option<KeptWorktree> {
        self.server.stop().await;
        if !self.integrated && self.workspace.changed() {
            return Some(KeptWorktree::new(self.workspace.location(), ""));
        }
        let location = self.workspace.location().to_path_buf();
        if let Err(error) = self.workspace.destroy().await {
            tracing::warn!(
                "the workspace {} of an agent stays: {error}",
                location.display()
            );
        }
        None
    }
}

/// Claude Code's id of an agent, `a` and 16 hexadecimal digits, taken from the id of its session.
fn agent_id(child: &str) -> String {
    let hex = child
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|digit| digit.to_ascii_lowercase())
        .chain(std::iter::repeat('0'))
        .take(16)
        .collect::<String>();
    format!("a{hex}")
}

/// The worktree of one subagent.
#[derive(Debug)]
struct AgentWorktree {
    made: Made,
    session: String,
}

impl AgentWorktree {
    /// Whether the agent changed something: a file, or a commit. When git cannot tell, it did:
    /// nothing is removed that might hold work.
    async fn changed(&self) -> bool {
        let status = git(&self.made.path, &["status", "--porcelain"]).await;
        let commits = match &self.made.base {
            Some(base) => {
                let range = format!("{base}..HEAD");
                git(&self.made.path, &["rev-list", "--count", &range]).await
            }
            None => Ok("0".to_owned()),
        };
        match (status, commits) {
            (Ok(status), Ok(commits)) => !status.is_empty() || commits != "0",
            _ => true,
        }
    }

    /// Removes the worktree and its branch when the agent changed nothing; else keeps both and
    /// says where they are.
    async fn finish(self, worktrees: &Worktrees) -> Option<KeptWorktree> {
        let made = &self.made;
        if self.changed().await {
            let branch = made.branch.clone().unwrap_or_default();
            return Some(KeptWorktree::new(&made.path, &branch));
        }
        let branch = made.branch.as_deref();
        let removed = worktrees
            .remove(&self.session, &made.root, &made.path, branch)
            .await;
        if let Err(error) = removed {
            tracing::warn!(
                "the worktree {} of an agent stays: {error}",
                made.path.display()
            );
        }
        None
    }
}

/// The worktrees of the running subagents, by subagent, until each finishes or ends.
#[derive(Clone)]
pub(crate) struct AgentWorktrees {
    service: Worktrees,
    open: Arc<Mutex<HashMap<String, AgentWorktree>>>,
    /// The Tomorrow Source workspaces of the running subagents, by subagent.
    workspaces: Arc<Mutex<HashMap<String, AgentWorkspace>>>,
    /// The servers of their tools, which the tools read.
    servers: WorkspaceServers,
    /// Tomorrow Source workspaces are made where the machine supports them: `worktree.tomorrowSource`,
    /// on by default.
    workspaces_allowed: bool,
    /// The session was told why its agents work in worktrees.
    told: Arc<AtomicBool>,
}

impl Default for AgentWorktrees {
    fn default() -> Self {
        Self::new(Worktrees::new(
            tmrw_hooks::Hooks::default(),
            WorktreeSettings::default(),
        ))
    }
}

impl AgentWorktrees {
    pub(crate) fn new(service: Worktrees) -> Self {
        let workspaces_allowed = service.tomorrow_source();
        Self {
            service,
            open: Arc::default(),
            workspaces: Arc::default(),
            servers: WorkspaceServers::default(),
            workspaces_allowed,
            told: Arc::default(),
        }
    }

    /// Git worktrees only, whatever the machine supports.
    #[cfg(test)]
    fn worktrees_only(mut self) -> Self {
        self.workspaces_allowed = false;
        self
    }

    /// The servers of the subagents' tools, for [`super::workspace_tools::InWorkspace`].
    pub(crate) fn servers(&self) -> &WorkspaceServers {
        &self.servers
    }

    /// Makes a workspace for the subagent `child` of `session` and moves its calls into it: a
    /// Tomorrow Source workspace where the machine supports it, else a git worktree.
    pub(crate) async fn open(
        &self,
        child: &str,
        session: &str,
        permissions: &Permissions,
    ) -> Result<(), String> {
        if self.workspaces_allowed && choice().await.is_tsrc() {
            return self
                .open_workspace(child, permissions)
                .await
                .map_err(|error| format!("Cannot create agent workspace: {error}"));
        }
        self.open_worktree(child, session, permissions).await
    }

    async fn open_workspace(&self, child: &str, permissions: &Permissions) -> Result<(), String> {
        let launch = permissions.launch_dir();
        let root = PathBuf::from(git(launch, &["rev-parse", "--show-toplevel"]).await?);
        if !root.starts_with(launch) {
            return Err(format!(
                "the repository {} is outside the launch directory",
                root.display()
            ));
        }
        let name = format!("agent-{}", agent_id(child));
        let spec = Spec {
            root: &root,
            name: &name,
        };
        let workspace = choice().await.create(spec, &self.service).await?;
        let path = workspace.path().to_path_buf();
        let proxy = match permissions.sandbox_source().current() {
            Some(sandbox) => sandbox
                .proxy_socket()
                .await
                .map(|socket| Some((socket, sandbox.workspace_rules()))),
            None => Ok(None),
        };
        let started = proxy
            .map_err(|error| format!("the sandbox proxy: {error}"))
            .and_then(|proxy| {
                let sandbox = proxy
                    .as_ref()
                    .map(|(socket, rules)| (socket.as_path(), rules.as_str()));
                ToolServer::start(&*workspace, sandbox)
            })
            .and_then(|server| {
                Worktree::new(&path, &path.join(".git"))
                    .map_err(|error| error.to_string())
                    .and_then(|sandboxed| permissions.enter_workspace(child, sandboxed))
                    .map(|()| server)
            });
        let server = match started {
            Ok(server) => Arc::new(server),
            Err(error) => {
                if let Err(left) = workspace.destroy().await {
                    tracing::warn!("the workspace of an agent stays: {left}");
                }
                return Err(error);
            }
        };
        self.servers.insert(child, server.clone());
        self.lock_workspaces().insert(
            child.to_owned(),
            AgentWorkspace {
                workspace,
                server,
                integrated: false,
            },
        );
        Ok(())
    }

    async fn open_worktree(
        &self,
        child: &str,
        session: &str,
        permissions: &Permissions,
    ) -> Result<(), String> {
        let name = format!("agent-{}", agent_id(child));
        let branch = format!("worktree-{name}");
        let made = self
            .service
            .create(Request {
                owner: child,
                session,
                launch: permissions.launch_dir(),
                name: &name,
                branch: &branch,
                what: "agent worktree",
                pooled: true,
            })
            .await?;
        let git_dir = made
            .git_dir
            .clone()
            .unwrap_or_else(|| made.path.join(".git"));
        let entered = Worktree::new(&made.path, &git_dir)
            .map_err(|error| error.to_string())
            .and_then(|sandboxed| permissions.enter_worktree(child, sandboxed));
        let worktree = AgentWorktree {
            made,
            session: session.to_owned(),
        };
        if let Err(error) = entered {
            worktree.finish(&self.service).await;
            return Err(format!("Cannot create agent worktree: {error}"));
        }
        self.lock().insert(child.to_owned(), worktree);
        if !self.told.swap(true, Ordering::Relaxed) {
            if let Some(reason) = fallback_reason().await {
                tmrw_core::report_workspace_fallback(reason).await;
            }
        }
        Ok(())
    }

    /// The files `child` changed that another agent changed too, new since the last call.
    pub(crate) async fn overlaps(&self, child: &str) -> Vec<tmrw_worktree::Overlap> {
        self.service.overlaps(child).await
    }

    /// Where the subagent `child` works, if it has a worktree.
    pub(crate) fn path_of(&self, child: &str) -> Option<PathBuf> {
        if let Some(open) = self.lock_workspaces().get(child) {
            return Some(open.workspace.path().to_path_buf());
        }
        self.lock()
            .get(child)
            .map(|worktree| worktree.made.path.clone())
    }

    /// The subagent `child` ended its turn: the work of its Tomorrow Source workspace is
    /// integrated. `Some` is what it must do first, for another turn; an integration that cannot
    /// run leaves the workspace to [`Self::finish`], which keeps it.
    pub(crate) async fn integrate(&self, child: &str) -> Option<String> {
        let server = {
            let workspaces = self.lock_workspaces();
            let open = workspaces.get(child)?;
            if open.integrated || !open.workspace.changed() {
                return None;
            }
            open.server.clone()
        };
        match server.integrate().await {
            Ok(None) => {
                if let Some(open) = self.lock_workspaces().get_mut(child) {
                    open.integrated = true;
                }
                None
            }
            Ok(Some(again)) => Some(again),
            Err(error) => {
                tracing::warn!("the work of an agent workspace is not integrated: {error}");
                None
            }
        }
    }

    /// The subagent `child` finished its task: its worktree goes, or stays when it changed it.
    pub(crate) async fn finish(&self, child: &str) -> Option<KeptWorktree> {
        if let Some(workspace) = self.take_workspace(child) {
            return workspace.finish().await;
        }
        let worktree = self.lock().remove(child)?;
        worktree.finish(&self.service).await
    }

    /// The run of `child` is over without [`Self::finish`]: it was stopped or failed. Its
    /// worktree goes in the background when it changed nothing.
    pub(crate) fn release(&self, child: &str) {
        if let Some(workspace) = self.take_workspace(child) {
            match tokio::runtime::Handle::try_current() {
                Ok(runtime) => drop(runtime.spawn(workspace.finish())),
                // Dropped, the server is killed with it; the workspace stays on disk.
                Err(_) => {
                    tracing::warn!("the workspace of an agent stays: no runtime to remove it")
                }
            }
            return;
        }
        let Some(worktree) = self.lock().remove(child) else {
            return;
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let service = self.service.clone();
                runtime.spawn(async move { worktree.finish(&service).await });
            }
            Err(_) => tracing::warn!(
                "the worktree {} of an agent stays: no runtime to remove it",
                worktree.made.path.display()
            ),
        }
    }

    fn take_workspace(&self, child: &str) -> Option<AgentWorkspace> {
        self.servers.remove(child);
        self.lock_workspaces().remove(child)
    }

    fn lock_workspaces(&self) -> std::sync::MutexGuard<'_, HashMap<String, AgentWorkspace>> {
        self.workspaces
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, AgentWorktree>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::PermissionMode;
    use crate::session::Audience;
    use std::path::Path;

    const CHILD: &str = "0123abcd-4567-89ef-0123-456789abcdef";

    /// Runs git in `dir` with an identity of its own and no signing, as a test needs.
    fn run_git(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    /// A repository with one commit, and the permissions of a session launched at its root.
    fn repository() -> (tempfile::TempDir, PathBuf, Permissions) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        run_git(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a.txt"), "a\n").unwrap();
        run_git(&root, &["add", "a.txt"]);
        run_git(&root, &["commit", "-q", "-m", "a"]);
        let permissions = Permissions::bare(&root, PermissionMode::Default, Audience::Headless);
        (dir, root, permissions)
    }

    fn branches(root: &Path) -> String {
        run_git(root, &["branch", "--list", "worktree-*"])
    }

    #[test]
    fn the_agent_id_is_claude_code_s() {
        assert_eq!(agent_id(CHILD), "a0123abcd456789ef");
        assert_eq!(agent_id("ab"), "aab00000000000000");
    }

    #[tokio::test]
    async fn the_greyed_line_is_the_machine_s_reason_only() {
        assert_eq!(fallback_reason().await, Choice::detect().fallback());
    }

    #[tokio::test]
    async fn without_the_setting_an_isolated_agent_gets_a_git_worktree() {
        let (_dir, root, permissions) = repository();
        let worktrees = AgentWorktrees::default();
        assert!(!worktrees.workspaces_allowed);
        worktrees.open(CHILD, "s", &permissions).await.unwrap();
        let path = worktrees.path_of(CHILD).unwrap();
        assert_eq!(
            path,
            tmrw_worktree::home(&root).join("agent-a0123abcd456789ef")
        );
        assert!(worktrees.servers().remove(CHILD).is_none());
        assert_eq!(worktrees.finish(CHILD).await, None);
    }

    #[tokio::test]
    async fn the_session_is_told_once() {
        let (_dir, _root, permissions) = repository();
        let worktrees = AgentWorktrees::default().worktrees_only();
        worktrees.open(CHILD, "s", &permissions).await.unwrap();
        assert!(worktrees.told.load(Ordering::Relaxed));
        let other = "fedcba98-7654-3210-fedc-ba9876543210";
        worktrees.open(other, "s", &permissions).await.unwrap();
        assert!(worktrees.finish(CHILD).await.is_none());
        assert!(worktrees.finish(other).await.is_none());
    }

    #[tokio::test]
    async fn an_unchanged_worktree_goes_with_its_branch() {
        let (_dir, root, permissions) = repository();
        let worktrees = AgentWorktrees::default().worktrees_only();

        worktrees.open(CHILD, "s", &permissions).await.unwrap();
        let path = worktrees.path_of(CHILD).unwrap();
        assert_eq!(
            path,
            tmrw_worktree::home(&root).join("agent-a0123abcd456789ef")
        );
        assert!(path.join("a.txt").is_file());
        assert_eq!(
            run_git(&path, &["branch", "--show-current"]),
            "worktree-agent-a0123abcd456789ef"
        );
        assert_eq!(permissions.current_dir(CHILD), path);
        assert_eq!(permissions.current_dir("other"), root);

        assert_eq!(worktrees.finish(CHILD).await, None);
        assert!(!path.exists());
        assert_eq!(branches(&root), "");
        assert_eq!(worktrees.path_of(CHILD), None);
        permissions.leave_worktree(CHILD);
        assert_eq!(permissions.current_dir(CHILD), root);
    }

    #[tokio::test]
    async fn a_worktree_with_a_changed_file_or_a_commit_stays_with_its_branch() {
        let (_dir, root, permissions) = repository();
        let worktrees = AgentWorktrees::default().worktrees_only();
        let branch = "worktree-agent-a0123abcd456789ef";

        worktrees.open(CHILD, "s", &permissions).await.unwrap();
        let path = worktrees.path_of(CHILD).unwrap();
        std::fs::write(path.join("a.txt"), "changed\n").unwrap();
        assert_eq!(
            worktrees.finish(CHILD).await,
            Some(KeptWorktree::new(&path, branch))
        );
        assert!(path.join("a.txt").is_file());

        let other = "fedcba98-7654-3210-fedc-ba9876543210";
        worktrees.open(other, "s", &permissions).await.unwrap();
        let committed = worktrees.path_of(other).unwrap();
        std::fs::write(committed.join("b.txt"), "b\n").unwrap();
        run_git(&committed, &["add", "b.txt"]);
        run_git(&committed, &["commit", "-q", "-m", "b"]);
        assert!(worktrees.finish(other).await.is_some());
        assert!(committed.exists());
        assert_eq!(branches(&root).lines().count(), 2);
    }

    #[tokio::test]
    async fn out_of_a_repository_no_worktree_is_made() {
        let dir = tempfile::tempdir().unwrap();
        let permissions =
            Permissions::bare(dir.path(), PermissionMode::Default, Audience::Headless);
        let error = AgentWorktrees::default()
            .worktrees_only()
            .open(CHILD, "s", &permissions)
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Cannot create agent worktree: not in a git repository"),
            "{error}"
        );
        assert!(error.contains("Configure WorktreeCreate and WorktreeRemove hooks"));
        assert!(!dir.path().join(".claude").exists());
    }

    #[tokio::test]
    async fn a_repository_whose_root_is_above_the_launch_directory_gets_none() {
        let (_dir, root, _) = repository();
        std::fs::create_dir(root.join("sub")).unwrap();
        let permissions = Permissions::bare(
            &root.join("sub"),
            PermissionMode::Default,
            Audience::Headless,
        );
        let error = AgentWorktrees::default()
            .worktrees_only()
            .open(CHILD, "s", &permissions)
            .await
            .unwrap_err();
        assert!(error.contains("lies outside the folder"), "{error}");
        assert!(!root.join(".claude").exists());
    }
}

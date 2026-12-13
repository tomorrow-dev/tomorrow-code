//! The file and shell tools of a subagent that works in a Tomorrow Source workspace (ADR 0021,
//! amendment of 2026-12-12). [`InWorkspace`] wraps Bash, Read, Edit, Write, Glob and Grep: a call
//! of a subagent that has a workspace goes to the [`ToolServer`] held inside it, where the paths
//! are the workspace's own; every other call stays here. The permissions are checked before, by
//! the [`Guarded`](super::permissions::Guarded) around it, on the same paths.
//!
//! [`serve`] is that server: the binary started inside the workspace, which runs the same tools at
//! the workspace path, and integrates the agent's work there at the end of its task. Its Bash runs
//! in a sandbox there when the host's is on, under the person's settings, attached to the host's proxy.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use futures::future::BoxFuture;
use serde_json::Value;
use tmrw_provider::{ToolContent, ToolSpec};
use tmrw_tools::{
    Bash, CALLER, Edit, Failure, FileState, Glob, Grep, OutputLimit, Read, ReportedCall, Tool,
    Write,
};
use tmrw_workspace::ToolServer;

/// The tool servers of the subagents that work in a workspace, by session.
#[derive(Clone, Default)]
pub(crate) struct WorkspaceServers(Arc<Mutex<HashMap<String, Arc<ToolServer>>>>);

impl WorkspaceServers {
    pub(crate) fn insert(&self, session: &str, server: Arc<ToolServer>) {
        self.lock().insert(session.to_owned(), server);
    }

    pub(crate) fn remove(&self, session: &str) -> Option<Arc<ToolServer>> {
        self.lock().remove(session)
    }

    /// The server of the session calling the tool, if it works in a workspace.
    fn of_caller(&self) -> Option<Arc<ToolServer>> {
        let session = CALLER.try_with(|caller| caller.session.clone()).ok()?;
        self.lock().get(&*session).cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<ToolServer>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A tool whose calls run in the caller's workspace when it has one.
pub(crate) struct InWorkspace<T> {
    tool: T,
    name: String,
    servers: WorkspaceServers,
}

impl<T: Tool> InWorkspace<T> {
    pub(crate) fn new(tool: T, servers: &WorkspaceServers) -> Self {
        let name = tool.spec().name;
        Self {
            tool,
            name,
            servers: servers.clone(),
        }
    }

    fn remote(
        &self,
        server: Arc<ToolServer>,
        input: Value,
    ) -> BoxFuture<'_, Result<ToolContent, Failure>> {
        Box::pin(async move {
            let ok = server.call_content(&self.name, input).await?;
            serde_json::from_value(ok).map_err(|error| Failure::from(error.to_string()))
        })
    }
}

impl<T: Tool> Tool for InWorkspace<T> {
    fn spec(&self) -> ToolSpec {
        self.tool.spec()
    }

    fn call(&self, input: Value) -> BoxFuture<'_, Result<String, String>> {
        match self.servers.of_caller() {
            Some(server) => Box::pin(async move { server.call(&self.name, input).await }),
            None => self.tool.call(input),
        }
    }

    fn concurrent(&self) -> bool {
        self.tool.concurrent()
    }

    fn output_limit(&self, input: &Value) -> OutputLimit {
        self.tool.output_limit(input)
    }

    fn call_content(&self, input: Value) -> BoxFuture<'_, Result<ToolContent, Failure>> {
        match self.servers.of_caller() {
            Some(server) => self.remote(server, input),
            None => self.tool.call_content(input),
        }
    }

    fn call_reported(&self, input: Value) -> ReportedCall<'_> {
        match self.servers.of_caller() {
            Some(server) => ReportedCall::plain(self.remote(server, input)),
            None => self.tool.call_reported(input),
        }
    }
}

/// Serves the tools of the workspace mounted at `work`, from inside it, until stdin closes.
pub fn serve(work: PathBuf) -> std::process::ExitCode {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return std::process::ExitCode::FAILURE;
    };
    let files = FileState::default();
    // With the host's proxy, the commands run under bwrap and seccomp here, and go out through it.
    let bash = match tmrw_workspace::server_sandbox() {
        Some((socket, rules)) => {
            match tmrw_sandbox::Sandbox::attached(work.clone(), &socket, &rules) {
                Ok(sandbox) => Bash::sandboxed(work.clone(), Arc::new(sandbox)),
                Err(error) => {
                    eprintln!("the sandbox of the workspace cannot start: {}", error.0);
                    return std::process::ExitCode::FAILURE;
                }
            }
        }
        None => Bash::new(work.clone()),
    };
    let tools: Arc<HashMap<String, Arc<dyn Tool>>> = Arc::new(
        [
            Arc::new(bash) as Arc<dyn Tool>,
            Arc::new(Read::new(files.clone())),
            Arc::new(Write::new(files.clone())),
            Arc::new(Edit::new(files)),
            Arc::new(Glob::new(work.clone())),
            Arc::new(Grep::new(work.clone())),
        ]
        .into_iter()
        .map(|tool| (tool.spec().name, tool))
        .collect(),
    );
    runtime.block_on(tmrw_workspace::serve(move |name, input| {
        if name == tmrw_workspace::INTEGRATE {
            let work = work.clone();
            return Box::pin(async move {
                tokio::task::spawn_blocking(move || tmrw_workspace::integrate(&work))
                    .await
                    .map_err(|error| error.to_string())?
            });
        }
        let tool = tools.get(&name).cloned();
        Box::pin(async move {
            let tool = tool.ok_or_else(|| format!("no tool {name} in the workspace"))?;
            let content = tool
                .call_content(input)
                .await
                .map_err(|failure| failure.into_content().text())?;
            serde_json::to_value(content).map_err(|error| error.to_string())
        })
    }));
    std::process::ExitCode::SUCCESS
}

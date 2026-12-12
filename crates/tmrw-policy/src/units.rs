//! Cuts a tool call into the parts a rule is checked against.

use std::path::PathBuf;

use serde_json::Value;

use crate::bash;
use crate::path;
use crate::tool::{EditTool, ReadTool, ToolKind};
use crate::web;
use crate::workspace::Workspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Edit,
}

#[derive(Debug)]
pub(crate) enum Subject {
    Command(bash::Command),
    Path {
        access: Access,
        requested: PathBuf,
        /// Where the path leads through symlinks.
        resolved: PathBuf,
    },
    Domain(String),
    /// A tool nothing is known about, such as an MCP tool.
    Opaque,
    /// The input lacks the field the tool acts on.
    Missing,
    /// Something that no allow rule may vouch for.
    Unanalyzable(&'static str),
}

#[derive(Debug)]
pub(crate) struct Unit {
    /// The name rules are matched against: the called tool, or `Read` / `Edit` for a redirect.
    pub(crate) tool: String,
    pub(crate) subject: Subject,
}

/// A call cut into its parts.
pub(crate) struct Call {
    pub(crate) units: Vec<Unit>,
    /// The Bash command, when it could be parsed.
    pub(crate) parsed: Option<bash::Parsed>,
}

impl Call {
    /// The folders a relative path of the call may be relative to: where the shell is, and where
    /// each `cd` of the command may lead. `None` when a `cd` goes where the text does not say.
    pub(crate) fn places(&self, workspace: &Workspace) -> Option<Vec<PathBuf>> {
        match &self.parsed {
            Some(parsed) => parsed.places(workspace.current(), workspace.home()),
            None => Some(vec![workspace.current().to_path_buf()]),
        }
    }
}

/// Cuts the calls made in one workspace.
pub(crate) struct Cutter<'a> {
    workspace: &'a Workspace,
}

impl<'a> Cutter<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn cut(&self, tool: &str, input: &Value) -> Call {
        let field = |name: &str| input.get(name).and_then(Value::as_str);
        let one = |subject| {
            vec![Unit {
                tool: tool.to_string(),
                subject,
            }]
        };
        let units = |units| Call {
            units,
            parsed: None,
        };
        // `Ticket` reads and writes a backlog: checked as a read or an edit of the one it writes.
        if tool == "Ticket" {
            let (name, access) = match field("action") {
                Some("read") => ("Read", Access::Read),
                _ => ("Edit", Access::Edit),
            };
            return units(vec![Unit {
                tool: name.to_owned(),
                subject: Self::path_at(access, self.workspace.backlog(field("id"))),
            }]);
        }
        match ToolKind::of(tool) {
            ToolKind::Bash => self.bash_call(tool, field("command")),
            ToolKind::Read(ReadTool::Read) => {
                units(one(self.path_subject(Access::Read, field("file_path"))))
            }
            ToolKind::Read(ReadTool::Lsp) => {
                units(one(self.path_subject(Access::Read, field("filePath"))))
            }
            ToolKind::Read(ReadTool::Grep | ReadTool::Glob) => units(one(
                self.path_subject(Access::Read, Some(field("path").unwrap_or(".")))
            )),
            ToolKind::Edit(EditTool::Edit | EditTool::Write | EditTool::MultiEdit) => {
                units(one(self.path_subject(Access::Edit, field("file_path"))))
            }
            ToolKind::Edit(EditTool::ApplyPatch) => {
                let paths = patch_paths(field("input").unwrap_or_default());
                if paths.is_empty() {
                    return units(one(Subject::Missing));
                }
                units(
                    paths
                        .into_iter()
                        .map(|path| Unit {
                            tool: tool.to_string(),
                            subject: self.path_subject(Access::Edit, Some(path)),
                        })
                        .collect(),
                )
            }
            ToolKind::Edit(EditTool::NotebookEdit) => {
                units(one(self.path_subject(Access::Edit, field("notebook_path"))))
            }
            ToolKind::Web => units(one(field("url")
                .and_then(web::host)
                .map_or(Subject::Missing, Subject::Domain))),
            _ => units(one(Subject::Opaque)),
        }
    }

    fn path_subject(&self, access: Access, raw: Option<&str>) -> Subject {
        let Some(raw) = raw else {
            return Subject::Missing;
        };
        Self::path_at(access, self.workspace.absolute(raw))
    }

    fn path_at(access: Access, requested: PathBuf) -> Subject {
        Subject::Path {
            access,
            resolved: path::resolve(&requested),
            requested,
        }
    }

    fn bash_call(&self, tool: &str, command: Option<&str>) -> Call {
        let unit = |tool: &str, subject| Unit {
            tool: tool.to_string(),
            subject,
        };
        let Some(command) = command else {
            return Call {
                units: vec![unit(tool, Subject::Missing)],
                parsed: None,
            };
        };
        let Some(parsed) = bash::parse(command) else {
            // Deny and ask rules still see the pieces; no allow rule vouches for the whole.
            let units = bash::fallback(command)
                .into_iter()
                .map(|piece| unit(tool, Subject::Command(piece)))
                .chain([unit(
                    tool,
                    Subject::Unanalyzable("its syntax cannot be read"),
                )])
                .collect();
            return Call {
                units,
                parsed: None,
            };
        };
        let places = parsed.places(self.workspace.current(), self.workspace.home());
        let redirects = parsed.redirects().iter().flat_map(|redirect| {
            let target = redirect.target();
            // `~` and `~/…` are the home folder; `~user` is someone else's.
            let unresolvable =
                (target.starts_with('~') && target != "~" && !target.starts_with("~/"))
                    || target.contains(['$', '`', '*', '?', '[']);
            if unresolvable {
                return vec![unit(
                    tool,
                    Subject::Unanalyzable("the shell expands where it writes or reads"),
                )];
            }
            let (name, access) = match redirect.writes() {
                true => ("Edit", Access::Edit),
                false => ("Read", Access::Read),
            };
            // A relative target is checked in each folder a `cd` may have led to.
            match &places {
                _ if target.starts_with(['/', '~']) => {
                    vec![unit(name, self.path_subject(access, Some(target)))]
                }
                Some(places) => places
                    .iter()
                    .map(|place| {
                        let requested = path::absolute(target, place, self.workspace.home());
                        unit(name, Self::path_at(access, requested))
                    })
                    .collect(),
                None => vec![unit(
                    tool,
                    Subject::Unanalyzable("a cd leads where the text does not say"),
                )],
            }
        });
        let units = parsed
            .commands()
            .iter()
            .cloned()
            .map(|command| unit(tool, Subject::Command(command)))
            .chain(redirects)
            .collect();
        Call {
            units,
            parsed: Some(parsed),
        }
    }
}

/// The files a patch adds, updates, deletes or moves to: each is a path the call edits.
fn patch_paths(patch: &str) -> Vec<&str> {
    patch
        .lines()
        .filter_map(|line| {
            [
                "*** Add File:",
                "*** Update File:",
                "*** Delete File:",
                "*** Move to:",
            ]
            .iter()
            .find_map(|header| line.trim().strip_prefix(header))
        })
        .map(str::trim)
        .collect()
}

//! The `tsrc.toml` tmrw proposes for a repository that has none (ADR 0021): build layers and a
//! verification guessed from the project's manifests (cargo, pnpm).

use std::fmt::Write as _;
use std::path::Path;

/// File name of the Tomorrow Source config, at the repository root.
pub const FILE: &str = "tsrc.toml";

/// A `tsrc.toml` guessed from the manifests found at a repository root.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Proposal {
    cargo: bool,
    pnpm: bool,
}

impl Proposal {
    /// Reads which manifests `root` holds.
    #[must_use]
    pub fn of(root: &Path) -> Self {
        Self {
            cargo: root.join("Cargo.toml").is_file(),
            pnpm: root.join("pnpm-lock.yaml").is_file(),
        }
    }

    /// The text of the proposed `tsrc.toml`; `None` when no known project was found.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        if !self.cargo && !self.pnpm {
            return None;
        }
        let mut text = String::from("# Proposed by tmrw (ADR 0021): review, then commit.\n");
        if self.cargo {
            text.push_str("\n[verify]\ncommand = \"cargo check --workspace --all-targets\"\n");
        }
        let mut layer = |dir: &str, warm: &str, key: &[&str]| {
            let key = key
                .iter()
                .map(|k| format!("\"{k}\""))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = write!(
                text,
                "\n[[build.layer]]\ndir = \"{dir}\"\nwarm = \"{warm}\"\nkey = [{key}]\n"
            );
        };
        if self.cargo {
            layer(
                "target",
                "cargo test --workspace --no-run",
                &["Cargo.lock", "rust-toolchain.toml"],
            );
        }
        if self.pnpm {
            layer(
                "node_modules",
                "pnpm install --frozen-lockfile",
                &["pnpm-lock.yaml"],
            );
        }
        Some(text)
    }

    /// Writes the proposal at `root` when the repository has no `tsrc.toml`, and returns whether
    /// it wrote one. An existing file is read as is and never touched.
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn write_if_absent(root: &Path) -> std::io::Result<bool> {
        let path = root.join(FILE);
        if path.exists() {
            return Ok(false);
        }
        let Some(text) = Self::of(root).text() else {
            return Ok(false);
        };
        std::fs::write(path, text)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposes_layers_from_manifests() {
        assert_eq!(Proposal::default().text(), None);
        let both = Proposal {
            cargo: true,
            pnpm: true,
        }
        .text()
        .unwrap();
        let config = tsrc_config::Config::parse(&both).unwrap();
        let dirs: Vec<_> = config.build.layer.iter().map(|l| l.dir.as_str()).collect();
        assert_eq!(dirs, ["target", "node_modules"]);
        assert!(config.verify.command.is_some());
        let pnpm = tsrc_config::Config::parse(
            &Proposal {
                cargo: false,
                pnpm: true,
            }
            .text()
            .unwrap(),
        )
        .unwrap();
        assert_eq!(pnpm.verify.command, None);
    }

    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        assert!(Proposal::write_if_absent(dir.path()).unwrap());
        std::fs::write(dir.path().join(FILE), "# mine\n").unwrap();
        assert!(!Proposal::write_if_absent(dir.path()).unwrap());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(FILE)).unwrap(),
            "# mine\n"
        );
    }
}

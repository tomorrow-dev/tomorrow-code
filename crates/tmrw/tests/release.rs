//! `release/release.sh` then `release/install.sh`, end to end in a throwaway repository: signed
//! binaries, targets in series or in one run, a stable resumed after an interruption, the install
//! from the release, a forged binary refused. No network: cargo, pnpm and gh are stand-ins
//! (`tests/fixtures/release-bin`), the origin and the download mirror are local folders.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const NEWS: &str =
    "## Unreleased\n\n#### Nouveautés\n\n- une nouveauté\n\n#### What's new\n\n- a novelty\n";

struct ReleaseBench {
    root: PathBuf,
}

impl ReleaseBench {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("tmrw-release-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bench = Self { root };
        for dir in ["repo/web/app", "home", "run", "tmp", "work", "mirror"] {
            fs::create_dir_all(bench.root.join(dir)).unwrap();
        }
        bench.sh(
            &bench.root,
            "git init -q --bare origin && git init -q -b main repo && cp -r \"$1\" repo/release",
            &[&release_dir()],
        );
        let repo = bench.repo();
        fs::write(
            repo.join("Cargo.toml"),
            "[workspace]\nmembers = []\nresolver = \"2\"\n\n[workspace.package]\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(repo.join("Cargo.lock"), "").unwrap();
        fs::write(repo.join("CHANGELOG.md"), format!("# Changelog\n\n{NEWS}")).unwrap();
        fs::write(repo.join("web/app/.keep"), "").unwrap();
        bench.sh(
            &repo,
            "git remote add origin \"$1\" && git add -A && git commit -q -m 'feat: start' && git push -q origin main",
            &[bench.origin().to_str().unwrap()],
        );
        bench.sh(
            &bench.root,
            "minisign -G -W -f -p key.pub -s key.sec >/dev/null",
            &[],
        );
        bench
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn origin(&self) -> PathBuf {
        self.root.join("origin")
    }

    fn mirror(&self) -> PathBuf {
        self.root.join("mirror")
    }

    fn public_key(&self) -> String {
        fs::read_to_string(self.root.join("key.pub"))
            .unwrap()
            .lines()
            .nth(1)
            .unwrap()
            .to_string()
    }

    fn path(&self) -> String {
        format!(
            "{}:{}",
            fixtures().display(),
            std::env::var("PATH").unwrap_or_default()
        )
    }

    fn sh(&self, dir: &Path, script: &str, args: &[&str]) -> Output {
        let out = Command::new("sh")
            .args(["-ec", script, "sh"])
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .output()
            .unwrap();
        assert!(out.status.success(), "{script}: {}", text(&out));
        out
    }

    fn release(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(self.repo().join("release/release.sh"));
        command
            .args(args)
            .current_dir(self.repo())
            .env("PATH", self.path())
            .env("HOME", self.root.join("home"))
            .env("TMPDIR", self.root.join("tmp"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("TMRW_RELEASE_DIR", self.root.join("work"))
            .env("MINISIGN_KEY", self.root.join("key.sec"))
            .env("TMRW_FAKE_BIN", env!("CARGO_BIN_EXE_tmrw"))
            .env("TMRW_FAKE_LOG", self.root.join("calls.log"))
            .env("TMRW_FAKE_GH_FAIL", self.root.join("gh-fails"))
            .env("TMRW_FAKE_ORIGIN", self.origin())
            .env("TMRW_FAKE_MIRROR", self.mirror())
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.com");
        for (key, value) in env {
            command.env(key, value);
        }
        command.output().unwrap()
    }

    fn fail_next_publication(&self) {
        fs::write(self.root.join("gh-fails"), "").unwrap();
    }

    fn push_commit(&self, message: &str) {
        self.sh(
            &self.repo(),
            "git pull -q origin main && git commit -q --allow-empty -m \"$1\" && git push -q origin main",
            &[message],
        );
    }

    fn calls(&self, prefix: &str) -> Vec<String> {
        fs::read_to_string(self.root.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with(prefix))
            .map(str::to_string)
            .collect()
    }

    fn cargo_calls(&self) -> Vec<String> {
        self.calls("zigbuild")
    }

    fn gh_calls(&self) -> Vec<String> {
        let log = fs::read_to_string(self.root.join("calls.log")).unwrap_or_default();
        log.split("gh release create")
            .skip(1)
            .map(str::to_string)
            .collect()
    }

    fn assets(&self, tag: &str) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = fs::read_dir(self.mirror().join(tag))
            .map(|dir| dir.map(|entry| entry.unwrap().path()).collect())
            .unwrap_or_default();
        found.sort();
        found
    }

    fn origin_git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.origin())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    fn verify(&self, asset: &Path) -> Output {
        Command::new("minisign")
            .arg("-V")
            .arg("-p")
            .arg(self.root.join("key.pub"))
            .arg("-m")
            .arg(asset)
            .arg("-x")
            .arg(format!("{}.minisig", asset.display()))
            .output()
            .unwrap()
    }

    fn home_bin(&self) -> PathBuf {
        self.root.join("home/.local/bin/tmrw")
    }

    fn install(&self, version: &str) -> Output {
        Command::new("sh")
            .arg(self.repo().join("release/install.sh"))
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("XDG_CONFIG_HOME", self.root.join("home/.config"))
            .env(
                "TMRW_RELEASE_BASE",
                format!("file://{}", self.mirror().display()),
            )
            .env("TMRW_RELEASE_KEY", self.public_key())
            .env("TMRW_CHANNEL", version)
            .env("TMRW_NO_DAEMON", "1")
            .output()
            .unwrap()
    }
}

impl Drop for ReleaseBench {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/release-bin")
}

fn release_dir() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../release")
        .to_str()
        .unwrap()
        .to_string()
}

fn host_target() -> String {
    format!("tmrw-{}-unknown-linux-musl", std::env::consts::ARCH)
}

#[test]
fn a_nightly_publishes_two_signed_targets() {
    let bench = ReleaseBench::new("nightly");
    let out = bench.release(&[], &[("TMRW_RELEASE_SERIAL", "1")]);
    assert!(out.status.success(), "{}", text(&out));

    let calls = bench.cargo_calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(
        calls
            .iter()
            .all(|call| call.matches("--target").count() == 1)
    );

    let assets = bench.assets("v0.1.0");
    assert_eq!(assets.len(), 4, "{assets:?}");
    let commit = bench.origin_git(&["rev-parse", "main"]).trim().to_string();
    for asset in assets
        .iter()
        .filter(|a| a.extension().is_none_or(|e| e != "minisig"))
    {
        let verified = bench.verify(asset);
        assert!(verified.status.success(), "{}", text(&verified));
        let name = asset.file_name().unwrap().to_str().unwrap();
        let target = name.trim_start_matches("tmrw-");
        let sig = fs::read_to_string(format!("{}.minisig", asset.display())).unwrap();
        assert!(
            sig.contains(&format!("trusted comment: tmrw 0.1.0 {target} {commit}")),
            "{sig}"
        );
    }
    let gh = bench.gh_calls();
    assert_eq!(gh.len(), 1);
    assert!(gh[0].contains("--prerelease"), "{gh:?}");
    let manifest = fs::read_to_string(bench.root.join("work/Cargo.toml")).unwrap();
    assert!(manifest.contains("version = \"0.1.0\""));
    let status = bench.sh(
        &bench.root.join("work"),
        "git status --porcelain --untracked-files=no",
        &[],
    );
    assert!(String::from_utf8_lossy(&status.stdout).trim().is_empty());
}

#[test]
fn targets_build_in_one_run_when_memory_suffices() {
    let bench = ReleaseBench::new("one-run");
    let out = bench.release(&[], &[("TMRW_RELEASE_SERIAL", "0")]);
    assert!(out.status.success(), "{}", text(&out));
    let calls = bench.cargo_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].matches("--target").count(), 2, "{calls:?}");
}

#[test]
fn an_interrupted_stable_resumes_after_main_moved() {
    let bench = ReleaseBench::new("resume");
    bench.fail_next_publication();
    let first = bench.release(&["--stable"], &[("TMRW_RELEASE_SERIAL", "1")]);
    assert!(!first.status.success(), "{}", text(&first));
    let subjects = bench.origin_git(&["log", "--format=%s", "main"]);
    assert!(subjects.contains("chore(release): v0.1.0"), "{subjects}");
    let version_commit = bench.origin_git(&["rev-parse", "main"]).trim().to_string();

    bench.push_commit("fix: later");
    let second = bench.release(&["--stable"], &[("TMRW_RELEASE_SERIAL", "1")]);
    assert!(second.status.success(), "{}", text(&second));

    let gh = bench.gh_calls();
    let last = gh.last().unwrap();
    assert!(
        last.contains(&format!("--target {version_commit}")),
        "{last}"
    );
    assert!(last.contains("--latest"), "{last}");
    let subjects = bench.origin_git(&["log", "--format=%s", "main"]);
    assert_eq!(
        subjects.matches("chore(release): v0.1.0").count(),
        1,
        "{subjects}"
    );
}

#[test]
fn the_release_installs_and_refuses_a_forged_binary() {
    let bench = ReleaseBench::new("install");
    let out = bench.release(&[], &[("TMRW_RELEASE_SERIAL", "1")]);
    assert!(out.status.success(), "{}", text(&out));

    let installed = bench.install("0.1.0");
    assert!(installed.status.success(), "{}", text(&installed));
    let version = Command::new(bench.home_bin())
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success(), "{}", text(&version));
    let config =
        fs::read_to_string(bench.root.join("home/.config/tmrw/tmrw.jsonc")).unwrap_or_default();
    assert!(config.contains("\"autoUpdates\": false"), "{config}");

    let before = fs::read(bench.home_bin()).unwrap();
    let forged = bench.mirror().join("v0.1.0").join(host_target());
    let mut bytes = fs::read(&forged).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(&forged, bytes).unwrap();
    let refused = bench.install("0.1.0");
    assert!(!refused.status.success(), "{}", text(&refused));
    assert!(
        text(&refused).contains("bad signature, nothing installed"),
        "{}",
        text(&refused)
    );
    assert_eq!(fs::read(bench.home_bin()).unwrap(), before);
}

#[test]
fn a_missing_version_says_so() {
    let bench = ReleaseBench::new("missing");
    let out = bench.release(&[], &[("TMRW_RELEASE_SERIAL", "1")]);
    assert!(out.status.success(), "{}", text(&out));
    let refused = bench.install("9.9.9");
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("no tmrw 9.9.9 for"),
        "{}",
        text(&refused)
    );
    assert!(!bench.home_bin().exists());
}

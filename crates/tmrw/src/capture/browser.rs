//! The headless browser of `tmrw capture`: the system's Chromium when it has one, else the
//! `chrome-headless-shell` of Chrome for Testing, downloaded once into tmrw's data and checked
//! against a pinned SHA-256. The shared libraries a server without a desktop lacks come from the
//! system's own packages (`apt-get download`, no root), unpacked beside it.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

/// The names of the browsers that speak the DevTools protocol, looked for in `PATH`.
const SYSTEM: [&str; 8] = [
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
    "chrome",
    "chrome-headless-shell",
    "microsoft-edge",
    "microsoft-edge-stable",
];

/// A browser `tmrw capture` can drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Browser {
    exe: PathBuf,
    /// The folders of the libraries tmrw unpacked for it, in front of the system's.
    libs: Vec<PathBuf>,
}

impl Browser {
    /// The browser of this machine: one in `PATH`, else the one tmrw downloaded into `data`.
    pub(crate) fn find(data: &Path) -> Option<Self> {
        Self::find_in(data, &std::env::var_os("PATH").unwrap_or_default())
    }

    /// The browser in `paths`, else the one tmrw downloaded into `data`.
    pub(crate) fn find_in(data: &Path, paths: &OsStr) -> Option<Self> {
        Self::on_path(paths).or_else(|| Shelf::new(data).installed())
    }

    fn on_path(paths: &OsStr) -> Option<Self> {
        std::env::split_paths(paths)
            .flat_map(|dir| SYSTEM.map(|name| dir.join(name)))
            .find(|path| path.is_file())
            .map(|exe| Self {
                exe,
                libs: Vec::new(),
            })
    }

    pub(crate) fn exe(&self) -> &Path {
        &self.exe
    }

    /// The command that starts it, with its libraries found.
    pub(crate) fn command(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(&self.exe);
        if let Some(path) = self.library_path() {
            command.env("LD_LIBRARY_PATH", path);
        }
        command
    }

    fn library_path(&self) -> Option<std::ffi::OsString> {
        if self.libs.is_empty() {
            return None;
        }
        let system = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
        std::env::join_paths(
            self.libs
                .iter()
                .cloned()
                .chain(std::env::split_paths(&system)),
        )
        .ok()
    }
}

/// The pinned build of Chrome for Testing, one per architecture.
struct Build {
    platform: &'static str,
    triplet: &'static str,
    sha256: &'static str,
}

const VERSION: &str = "159.0.8154.59";

const BUILDS: [(&str, Build); 2] = [
    (
        "x86_64",
        Build {
            platform: "linux64",
            triplet: "x86_64-linux-gnu",
            sha256: "175781202ddace36fc99c5f7ea3d610bb43a6e0bebe318ac61fd4480b0d3f693",
        },
    ),
    (
        "aarch64",
        Build {
            platform: "linux-arm64",
            triplet: "aarch64-linux-gnu",
            sha256: "d5ab64c278bdc6902aa45101a5b35901436e6f1334c4792a5272a1f1976f1359",
        },
    ),
];

/// How long a failed download keeps tmrw from trying again.
const RETRY_AFTER: Duration = Duration::from_secs(24 * 3600);

/// The Debian and Ubuntu packages of the libraries the headless shell links, by soname prefix:
/// the first name that exists in the system's archive is taken (`t64` on Debian 13, Ubuntu 24.04).
const PACKAGES: [(&str, &[&str]); 26] = [
    ("libnspr4.so", &["libnspr4"]),
    ("libplc4.so", &["libnspr4"]),
    ("libplds4.so", &["libnspr4"]),
    ("libnss3.so", &["libnss3"]),
    ("libnssutil3.so", &["libnss3"]),
    ("libsmime3.so", &["libnss3"]),
    ("libatk-1.0.so", &["libatk1.0-0t64", "libatk1.0-0"]),
    (
        "libatk-bridge-2.0.so",
        &["libatk-bridge2.0-0t64", "libatk-bridge2.0-0"],
    ),
    ("libatspi.so", &["libatspi2.0-0t64", "libatspi2.0-0"]),
    ("libasound.so", &["libasound2t64", "libasound2"]),
    ("libcups.so", &["libcups2t64", "libcups2"]),
    ("libXdamage.so", &["libxdamage1"]),
    ("libXcomposite.so", &["libxcomposite1"]),
    ("libXrandr.so", &["libxrandr2"]),
    ("libXfixes.so", &["libxfixes3"]),
    ("libXext.so", &["libxext6"]),
    ("libX11.so", &["libx11-6"]),
    ("libxcb.so", &["libxcb1"]),
    ("libxkbcommon.so", &["libxkbcommon0"]),
    ("libgbm.so", &["libgbm1"]),
    ("libdrm.so", &["libdrm2"]),
    ("libwayland-server.so", &["libwayland-server0"]),
    ("libdbus-1.so", &["libdbus-1-3"]),
    ("libexpat.so", &["libexpat1"]),
    ("libcairo.so", &["libcairo2"]),
    ("libpango-1.0.so", &["libpango-1.0-0"]),
];

/// The folder of tmrw's data where its own browser lives: `<data>/browser`.
pub(crate) struct Shelf {
    home: PathBuf,
}

impl Shelf {
    pub(crate) fn new(data: &Path) -> Self {
        Self {
            home: data.join("browser"),
        }
    }

    fn build() -> Option<&'static Build> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        BUILDS
            .iter()
            .find(|(arch, _)| *arch == std::env::consts::ARCH)
            .map(|(_, build)| build)
    }

    fn folder(&self) -> PathBuf {
        self.home.join(VERSION)
    }

    fn browser_in(folder: &Path, build: &Build) -> Browser {
        let root = folder.join("root");
        Browser {
            exe: folder
                .join(format!("chrome-headless-shell-{}", build.platform))
                .join("chrome-headless-shell"),
            libs: vec![
                root.join("usr/lib").join(build.triplet),
                root.join("lib").join(build.triplet),
            ],
        }
    }

    /// The browser tmrw downloaded, once it is whole.
    pub(crate) fn installed(&self) -> Option<Browser> {
        let browser = Self::browser_in(&self.folder(), Self::build()?);
        browser.exe.is_file().then_some(browser)
    }

    fn failure(&self) -> PathBuf {
        self.home.join("failed")
    }

    /// Whether tmrw may download its browser here: a build exists for this machine and no
    /// download failed in the last day.
    pub(crate) fn fetchable(&self) -> bool {
        Self::build().is_some() && self.recent_failure().is_none()
    }

    /// Whether a build of the browser is published for this machine.
    pub(crate) fn published() -> bool {
        Self::build().is_some()
    }

    /// The error of a download that failed in the last day.
    pub(crate) fn recent_failure(&self) -> Option<String> {
        let recent = std::fs::metadata(self.failure())
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .is_some_and(|age| age < RETRY_AFTER);
        recent.then(|| std::fs::read_to_string(self.failure()).unwrap_or_default())
    }

    /// Downloads, checks and unpacks the browser, with the libraries it lacks; a failure is kept a
    /// day so that nobody downloads again and again.
    pub(crate) async fn fetch(&self) -> Result<Browser, String> {
        let build = Self::build().ok_or_else(|| {
            format!(
                "no headless Chromium is published for {}",
                std::env::consts::ARCH
            )
        })?;
        std::fs::create_dir_all(&self.home).map_err(|error| error.to_string())?;
        let _lock = self.lock().await?;
        if let Some(browser) = self.installed() {
            return Ok(browser);
        }
        let outcome = self.download(build).await;
        match &outcome {
            Ok(_) => {
                let _ = std::fs::remove_file(self.failure());
            }
            Err(error) => {
                let _ = std::fs::write(self.failure(), error);
            }
        }
        outcome
    }

    /// One download at a time, between the daemon and the commands.
    async fn lock(&self) -> Result<std::fs::File, String> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.home.join(".lock"))
            .map_err(|error| error.to_string())?;
        tokio::task::spawn_blocking(move || fs4::FileExt::lock(&file).map(|()| file))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())
    }

    async fn download(&self, build: &Build) -> Result<Browser, String> {
        let url = format!(
            "https://storage.googleapis.com/chrome-for-testing-public/{VERSION}/{0}/chrome-headless-shell-{0}.zip",
            build.platform
        );
        let client = reqwest::Client::builder()
            .user_agent(concat!("tmrw/", env!("TMRW_VERSION")))
            .build()
            .map_err(|error| error.to_string())?;
        let response = client
            .get(&url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| format!("cannot download {url}: {error}"))?;
        let bytes = response
            .bytes()
            .await
            .map_err(|error| format!("cannot download {url}: {error}"))?;
        Archive::new(bytes.to_vec(), build.sha256)?.unpack_into(&self.home, &self.folder(), build)
    }
}

/// A downloaded archive whose digest is the pinned one.
struct Archive {
    bytes: Vec<u8>,
}

impl Archive {
    fn new(bytes: Vec<u8>, sha256: &str) -> Result<Self, String> {
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if digest != sha256 {
            return Err(format!(
                "the downloaded browser does not match its pinned SHA-256 ({digest})"
            ));
        }
        Ok(Self { bytes })
    }

    /// Unpacks into a staging folder of `home`, adds the missing libraries, then moves it to
    /// `folder` whole.
    fn unpack_into(self, home: &Path, folder: &Path, build: &Build) -> Result<Browser, String> {
        let staging = tempfile::Builder::new()
            .prefix(".unpacking-")
            .tempdir_in(home)
            .map_err(|error| error.to_string())?;
        zip::ZipArchive::new(std::io::Cursor::new(self.bytes))
            .and_then(|mut zip| zip.extract(staging.path()))
            .map_err(|error| format!("cannot unpack the browser: {error}"))?;
        let browser = Shelf::browser_in(staging.path(), build);
        std::fs::set_permissions(
            &browser.exe,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .map_err(|error| error.to_string())?;
        Libraries::complete(&browser, &staging.path().join("root"))?;
        let _ = std::fs::remove_dir_all(folder);
        std::fs::rename(staging.keep(), folder).map_err(|error| error.to_string())?;
        Ok(Shelf::browser_in(folder, build))
    }
}

/// The shared libraries a browser lacks on this machine, and their completion from the system's
/// packages.
struct Libraries;

impl Libraries {
    /// The sonames `ldd` does not find for `browser`.
    fn missing(browser: &Browser) -> Result<Vec<String>, String> {
        let mut ldd = std::process::Command::new("ldd");
        ldd.arg(&browser.exe);
        if let Some(path) = browser.library_path() {
            ldd.env("LD_LIBRARY_PATH", path);
        }
        let output = ldd
            .output()
            .map_err(|error| format!("cannot run ldd: {error}"))?;
        Ok(Self::not_found(&String::from_utf8_lossy(&output.stdout)))
    }

    fn not_found(ldd: &str) -> Vec<String> {
        ldd.lines()
            .filter(|line| line.contains("=> not found"))
            .filter_map(|line| line.split_whitespace().next())
            .map(str::to_owned)
            .collect()
    }

    /// The packages that may hold `soname`, the newer names first.
    fn packages_of(soname: &str) -> Option<&'static [&'static str]> {
        PACKAGES
            .iter()
            .find(|(prefix, _)| soname.starts_with(prefix))
            .map(|(_, packages)| *packages)
    }

    /// Unpacks into `root` the packages of the libraries `browser` lacks, until none lacks; three
    /// rounds at most, for the libraries those packages need in turn.
    fn complete(browser: &Browser, root: &Path) -> Result<(), String> {
        for _ in 0..3 {
            let missing = Self::missing(browser)?;
            if missing.is_empty() {
                return Ok(());
            }
            let debs = tempfile::tempdir().map_err(|error| error.to_string())?;
            for soname in &missing {
                let packages = Self::packages_of(soname).ok_or_else(|| {
                    format!("the browser needs {soname}, which tmrw cannot install: install it")
                })?;
                Self::fetch_package(packages, debs.path())
                    .map_err(|error| format!("the browser needs {soname}: {error}"))?;
            }
            for deb in std::fs::read_dir(debs.path()).map_err(|error| error.to_string())? {
                let deb = deb.map_err(|error| error.to_string())?.path();
                let status = std::process::Command::new("dpkg-deb")
                    .arg("-x")
                    .arg(&deb)
                    .arg(root)
                    .status()
                    .map_err(|error| format!("cannot run dpkg-deb: {error}"))?;
                if !status.success() {
                    return Err(format!("cannot unpack {}", deb.display()));
                }
            }
        }
        match Self::missing(browser)?.as_slice() {
            [] => Ok(()),
            missing => Err(format!(
                "the browser still lacks {}: install them",
                missing.join(", ")
            )),
        }
    }

    /// The first of `packages` the system's archive has, downloaded into `into` by apt, which
    /// checks it against its signed index.
    fn fetch_package(packages: &[&str], into: &Path) -> Result<(), String> {
        for package in packages {
            let done = std::process::Command::new("apt-get")
                .args(["download", "-q", package])
                .current_dir(into)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map_err(|_| "apt-get is not available here: install it".to_owned())?;
            if done.success() {
                return Ok(());
            }
        }
        Err(format!(
            "apt-get could not download {}",
            packages.join(" or ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_in_path_is_found_before_the_downloaded_one() {
        let bin = tempfile::tempdir().unwrap();
        assert_eq!(Browser::on_path(bin.path().as_os_str()), None);
        std::fs::write(bin.path().join("chromium"), "").unwrap();
        let found = Browser::on_path(bin.path().as_os_str()).unwrap();
        assert_eq!(found.exe(), bin.path().join("chromium"));
        assert_eq!(found.library_path(), None);
    }

    #[test]
    fn the_downloaded_browser_counts_only_once_whole() {
        let data = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(data.path());
        assert_eq!(shelf.installed(), None);
        let Some(build) = Shelf::build() else {
            return;
        };
        let browser = Shelf::browser_in(&shelf.folder(), build);
        std::fs::create_dir_all(browser.exe.parent().unwrap()).unwrap();
        std::fs::write(&browser.exe, "").unwrap();
        assert_eq!(shelf.installed(), Some(browser.clone()));
        let path = browser.library_path().unwrap();
        assert!(std::env::split_paths(&path).any(|dir| dir.ends_with(build.triplet)));
    }

    #[test]
    fn a_failed_download_waits_a_day() {
        let data = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(data.path());
        assert_eq!(shelf.fetchable(), Shelf::build().is_some());
        std::fs::create_dir_all(&shelf.home).unwrap();
        std::fs::write(shelf.failure(), "offline").unwrap();
        assert!(!shelf.fetchable());
    }

    #[test]
    fn an_archive_whose_digest_differs_is_refused() {
        assert!(Archive::new(b"not chromium".to_vec(), BUILDS[0].1.sha256).is_err());
        let digest: String = Sha256::digest(b"x")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert!(Archive::new(b"x".to_vec(), &digest).is_ok());
    }

    #[test]
    fn the_missing_libraries_map_to_packages() {
        let ldd = "\tlinux-vdso.so.1 (0x00007ffd)\n\tlibnss3.so => not found\n\tlibasound.so.2 => not found\n\tlibc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x1)\n";
        let missing = Libraries::not_found(ldd);
        assert_eq!(missing, ["libnss3.so", "libasound.so.2"]);
        assert_eq!(Libraries::packages_of("libnss3.so"), Some(&["libnss3"][..]));
        assert_eq!(
            Libraries::packages_of("libasound.so.2"),
            Some(&["libasound2t64", "libasound2"][..])
        );
        assert_eq!(Libraries::packages_of("libunknown.so.1"), None);
    }
}

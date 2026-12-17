//! `tmrw capture`: screenshots of a page by a headless Chromium driven over the DevTools
//! protocol, for the visual proof of the items of the interface. One browser takes every shot of
//! a command: desktop 1440 px, mobile 390 px and dark, whole page, once the network is idle, with
//! the errors of the console. The browser runs in Chromium's sandbox; on a host that refuses it
//! (root, no unprivileged user namespaces) it runs without, and every capture says so.

mod browser;
mod cdp;

use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{Value, json};
use tokio::time::Instant;

pub(crate) use browser::{Browser, Shelf};
use cdp::{Cdp, Sandbox};

use crate::cli::CaptureArgs;

/// The exit code of `tmrw capture` when no browser can be had on this machine.
pub const NO_BROWSER: u8 = 3;

/// How long a server that refuses the connection is waited for: the one just started.
const SERVER: Duration = Duration::from_secs(60);
/// How long a page may take to reach an idle network; past it, it is captured as it is.
const IDLE: Duration = Duration::from_secs(30);
/// The tallest whole page captured, in CSS pixels.
const TALLEST: f64 = 16_384.0;

/// One capture: its width, its theme and its file.
#[derive(Debug, Clone, PartialEq)]
struct Shot {
    width: u32,
    dark: bool,
    file: PathBuf,
}

impl Shot {
    /// The shots `out` asks for: a `.png` is one shot, a folder the three of the visual proof.
    fn plan(out: &Path, width: Option<u32>, dark: bool) -> Vec<Self> {
        if out
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            return vec![Self {
                width: width.unwrap_or(1440),
                dark,
                file: out.to_path_buf(),
            }];
        }
        [
            ("desktop.png", 1440, false),
            ("mobile.png", 390, false),
            ("dark.png", 1440, true),
        ]
        .into_iter()
        .map(|(name, width, dark)| Self {
            width,
            dark,
            file: out.join(name),
        })
        .collect()
    }

    fn mobile(&self) -> bool {
        self.width < 600
    }

    fn height(&self) -> u32 {
        if self.mobile() { 844 } else { 900 }
    }
}

/// A tab of the browser, closed once its shot is taken.
struct Tab<'a> {
    cdp: &'a mut Cdp,
    target: String,
    session: String,
    /// The errors of the console met so far.
    errors: Vec<String>,
}

impl<'a> Tab<'a> {
    async fn open(cdp: &'a mut Cdp, shot: &Shot) -> Result<Self, String> {
        let target = cdp
            .call(None, "Target.createTarget", json!({ "url": "about:blank" }))
            .await?["targetId"]
            .as_str()
            .ok_or("no target")?
            .to_owned();
        let session = cdp
            .call(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target, "flatten": true }),
            )
            .await?["sessionId"]
            .as_str()
            .ok_or("no session")?
            .to_owned();
        let mut tab = Self {
            cdp,
            target,
            session,
            errors: Vec::new(),
        };
        for method in ["Page.enable", "Runtime.enable", "Log.enable"] {
            tab.call(method, json!({})).await?;
        }
        tab.call("Page.setLifecycleEventsEnabled", json!({ "enabled": true }))
            .await?;
        tab.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": shot.width,
                "height": shot.height(),
                "deviceScaleFactor": 1,
                "mobile": shot.mobile(),
            }),
        )
        .await?;
        let scheme = if shot.dark { "dark" } else { "light" };
        tab.call(
            "Emulation.setEmulatedMedia",
            json!({ "features": [{ "name": "prefers-color-scheme", "value": scheme }] }),
        )
        .await?;
        Ok(tab)
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.cdp.call(Some(&self.session), method, params).await
    }

    /// Opens `url`, waiting up to a minute for a server that is still starting, then for the
    /// network to be idle.
    async fn load(&mut self, url: &str) -> Result<(), String> {
        let started = Instant::now();
        let loader = loop {
            let navigated = self.call("Page.navigate", json!({ "url": url })).await?;
            match navigated["errorText"].as_str() {
                None | Some("") => break navigated["loaderId"].as_str().unwrap_or("").to_owned(),
                Some(error)
                    if error.contains("ERR_CONNECTION_REFUSED") && started.elapsed() < SERVER =>
                {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Some(error) => return Err(format!("cannot open {url}: {error}")),
            }
        };
        let until = Instant::now() + IDLE;
        while let Some(event) = self.cdp.event(until).await {
            if event["sessionId"].as_str() != Some(&self.session) {
                continue;
            }
            let params = &event["params"];
            if event["method"] == "Page.lifecycleEvent"
                && params["name"] == "networkIdle"
                && (loader.is_empty() || params["loaderId"] == loader.as_str())
            {
                return Ok(());
            }
            self.errors.extend(Self::error_of(&event));
        }
        Ok(())
    }

    /// The error of the console `event` reports, if it is one.
    fn error_of(event: &Value) -> Option<String> {
        let params = &event["params"];
        match event["method"].as_str()? {
            "Runtime.consoleAPICalled" if params["type"] == "error" => Some(
                params["args"]
                    .as_array()?
                    .iter()
                    .map(|arg| {
                        arg["value"]
                            .as_str()
                            .map(str::to_owned)
                            .or_else(|| arg["description"].as_str().map(str::to_owned))
                            .unwrap_or_else(|| arg["value"].to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            "Runtime.exceptionThrown" => {
                let details = &params["exceptionDetails"];
                details["exception"]["description"]
                    .as_str()
                    .or_else(|| details["text"].as_str())
                    .map(str::to_owned)
            }
            "Log.entryAdded" if params["entry"]["level"] == "error" => {
                let entry = &params["entry"];
                if Self::is_implicit_favicon(entry) {
                    return None;
                }
                let text = entry["text"].as_str()?;
                Some(match entry["url"].as_str() {
                    Some(url) if !url.is_empty() => format!("{text} ({url})"),
                    _ => text.to_owned(),
                })
            }
            _ => None,
        }
    }

    /// The browser's own request for `/favicon.ico`, which the page never made.
    fn is_implicit_favicon(entry: &Value) -> bool {
        if entry["source"] != "network" {
            return false;
        }
        let Some(url) = entry["url"].as_str() else {
            return false;
        };
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        let path_and_more = rest.find('/').map_or("", |i| &rest[i..]);
        let path = path_and_more.split(['?', '#']).next().unwrap_or("");
        path == "/favicon.ico"
    }

    /// The whole page as a PNG, `width` wide.
    async fn screenshot(&mut self, shot: &Shot) -> Result<Vec<u8>, String> {
        let metrics = self.call("Page.getLayoutMetrics", json!({})).await?;
        let content = &metrics["cssContentSize"];
        let height = content["height"]
            .as_f64()
            .or_else(|| metrics["contentSize"]["height"].as_f64())
            .unwrap_or(f64::from(shot.height()))
            .clamp(f64::from(shot.height()), TALLEST)
            .ceil();
        let png = self
            .call(
                "Page.captureScreenshot",
                json!({
                    "format": "png",
                    "captureBeyondViewport": true,
                    "clip": { "x": 0, "y": 0, "width": shot.width, "height": height, "scale": 1 },
                }),
            )
            .await?;
        base64::engine::general_purpose::STANDARD
            .decode(png["data"].as_str().ok_or("no screenshot")?)
            .map_err(|error| error.to_string())
    }

    /// Closes the tab and gives the errors of its console, those met while capturing included.
    async fn close(mut self) -> Vec<String> {
        let _ = self
            .cdp
            .call(
                None,
                "Target.closeTarget",
                json!({ "targetId": self.target }),
            )
            .await;
        while let Some(event) = self.cdp.event(Instant::now()).await {
            if event["sessionId"].as_str() == Some(&self.session) {
                self.errors.extend(Self::error_of(&event));
            }
        }
        self.errors
    }
}

/// Takes `shot` of `url` in a tab of `cdp`; gives the errors of the console.
async fn take(cdp: &mut Cdp, url: &str, shot: &Shot) -> Result<Vec<String>, String> {
    let mut tab = Tab::open(cdp, shot).await?;
    let png = match tab.load(url).await {
        Ok(()) => tab.screenshot(shot).await,
        Err(error) => Err(error),
    };
    let errors = tab.close().await;
    let png = png?;
    if let Some(folder) = shot.file.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    std::fs::write(&shot.file, png)
        .map_err(|error| format!("cannot write {}: {error}", shot.file.display()))?;
    Ok(errors)
}

/// The browser of this machine, downloaded first when none is here and tmrw may fetch one:
/// never from the sandbox of a session, whose network and files hold the download.
async fn browser(data: &Path) -> Result<Browser, String> {
    if let Some(browser) = Browser::find(data) {
        return Ok(browser);
    }
    let shelf = Shelf::new(data);
    if std::env::var_os("TMRW_SANDBOX").is_some() || !shelf.fetchable() {
        return Err(
            "no browser on this machine (no Chromium in PATH, none downloaded by tmrw)".into(),
        );
    }
    eprintln!("Downloading a headless Chromium into tmrw's data, once…");
    shelf
        .fetch()
        .await
        .map_err(|error| format!("no browser on this machine: {error}"))
}

/// What `tmrw doctor` says of the browser of the captures, and the problem when there is none.
pub(crate) fn health(data: &Path, lang: tmrw_config::Lang) -> (Vec<String>, Vec<String>) {
    health_in(data, &std::env::var_os("PATH").unwrap_or_default(), lang)
}

fn health_in(
    data: &Path,
    paths: &std::ffi::OsStr,
    lang: tmrw_config::Lang,
) -> (Vec<String>, Vec<String>) {
    let label = lang.pick("Navigateur", "Browser");
    if let Some(browser) = Browser::find_in(data, paths) {
        return (
            vec![format!("{label}: {}", browser.exe().display())],
            Vec::new(),
        );
    }
    let shelf = Shelf::new(data);
    let problem = match shelf.recent_failure() {
        Some(error) => format!(
            "{} {error}",
            lang.pick(
                "Navigateur de capture absent, son téléchargement a échoué :",
                "No capture browser, its download failed:"
            )
        ),
        None if Shelf::published() => lang
            .pick(
                "Navigateur de capture pas encore téléchargé : le daemon le télécharge à son démarrage, ou `tmrw capture`",
                "Capture browser not downloaded yet: the daemon downloads it when it starts, or `tmrw capture`",
            )
            .to_owned(),
        None => lang
            .pick(
                "Navigateur de capture absent et aucun n'est publié pour cette machine : installez Chromium",
                "No capture browser and none is published for this machine: install Chromium",
            )
            .to_owned(),
    };
    (
        vec![format!("{label}: {}", lang.pick("absent", "missing"))],
        vec![problem],
    )
}

/// Whether the captures can be taken on this machine now.
pub(crate) fn available() -> bool {
    tmrw_config::Dirs::from_env().is_ok_and(|dirs| Browser::find(dirs.data()).is_some())
}

/// Whether the captures of an item started now can be taken by the time it shows its result: a
/// browser is here, or tmrw starts downloading its own, once per process.
pub(crate) fn prepare() -> bool {
    let Ok(dirs) = tmrw_config::Dirs::from_env() else {
        return false;
    };
    if Browser::find(dirs.data()).is_some() {
        return true;
    }
    let shelf = Shelf::new(dirs.data());
    if !shelf.fetchable() {
        return false;
    }
    static FETCH: Once = Once::new();
    FETCH.call_once(|| {
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            if let Ok(runtime) = runtime
                && let Err(error) = runtime.block_on(shelf.fetch())
            {
                tracing::warn!("the headless browser of the captures: {error}");
            }
        });
    });
    true
}

/// `tmrw capture`: its exit code.
pub async fn run(args: &CaptureArgs, out: &mut dyn std::io::Write) -> u8 {
    let data = match tmrw_config::Dirs::from_env() {
        Ok(dirs) => dirs.data().to_path_buf(),
        Err(error) => {
            eprintln!("Error: {error}");
            return 1;
        }
    };
    let browser = match browser(&data).await {
        Ok(browser) => browser,
        Err(error) => {
            eprintln!("{error}");
            return NO_BROWSER;
        }
    };
    let (Some(url), Some(target)) = (&args.url, &args.out) else {
        let _ = writeln!(out, "{}", browser.exe().display());
        return 0;
    };
    match capture(
        &browser,
        url,
        &Shot::plan(target, args.width, args.dark),
        out,
    )
    .await
    {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    }
}

async fn capture(
    browser: &Browser,
    url: &str,
    shots: &[Shot],
    out: &mut dyn std::io::Write,
) -> Result<(), String> {
    let mut cdp = Cdp::launch(browser).await?;
    if cdp.sandbox() == Sandbox::Off {
        let _ = writeln!(
            out,
            "The browser runs without its sandbox: this host refuses it (root, or no unprivileged user namespaces)."
        );
    }
    let mut errors: Vec<String> = Vec::new();
    for shot in shots {
        for error in take(&mut cdp, url, shot).await? {
            if !errors.contains(&error) {
                errors.push(error);
            }
        }
        let theme = if shot.dark { ", dark" } else { "" };
        let _ = writeln!(out, "{} ({} px{theme})", shot.file.display(), shot.width);
    }
    match errors.as_slice() {
        [] => {
            let _ = writeln!(out, "No error in the console.");
        }
        errors => {
            let _ = writeln!(out, "Errors in the console:");
            for error in errors {
                let _ = writeln!(out, "- {error}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_gets_the_three_shots_of_the_visual_proof() {
        let shots = Shot::plan(Path::new("proof"), None, false);
        let names: Vec<(String, u32, bool)> = shots
            .iter()
            .map(|shot| (shot.file.display().to_string(), shot.width, shot.dark))
            .collect();
        assert_eq!(
            names,
            [
                ("proof/desktop.png".to_owned(), 1440, false),
                ("proof/mobile.png".to_owned(), 390, false),
                ("proof/dark.png".to_owned(), 1440, true),
            ]
        );
        let one = Shot::plan(Path::new("a/b.PNG"), Some(390), true);
        assert_eq!(one.len(), 1);
        assert!(one[0].mobile() && one[0].dark);
    }

    #[test]
    fn the_console_errors_are_read_from_the_events() {
        let console = json!({ "method": "Runtime.consoleAPICalled", "params": { "type": "error", "args": [{ "type": "string", "value": "boom" }] } });
        assert_eq!(Tab::error_of(&console).as_deref(), Some("boom"));
        let log = json!({ "method": "Runtime.consoleAPICalled", "params": { "type": "log", "args": [] } });
        assert_eq!(Tab::error_of(&log), None);
        let thrown = json!({ "method": "Runtime.exceptionThrown", "params": { "exceptionDetails": { "text": "Uncaught", "exception": { "description": "TypeError: x" } } } });
        assert_eq!(Tab::error_of(&thrown).as_deref(), Some("TypeError: x"));
        let network = json!({ "method": "Log.entryAdded", "params": { "entry": { "level": "error", "text": "404", "url": "http://x/a.js" } } });
        assert_eq!(
            Tab::error_of(&network).as_deref(),
            Some("404 (http://x/a.js)")
        );
        for (url, kept) in [
            ("http://127.0.0.1:8765/favicon.ico", false),
            ("http://x/favicon.ico?v=2", false),
            ("http://x/static/favicon.ico", true),
        ] {
            let entry = json!({ "method": "Log.entryAdded", "params": { "entry": { "level": "error", "source": "network", "text": "404", "url": url } } });
            assert_eq!(Tab::error_of(&entry).is_some(), kept, "{url}");
        }
    }

    #[test]
    fn the_doctor_tells_whether_the_capture_browser_is_here() {
        let data = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let (lines, problems) =
            health_in(data.path(), bin.path().as_os_str(), tmrw_config::Lang::En);
        assert_eq!(lines, ["Browser: missing"]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        std::fs::write(bin.path().join("chromium"), "").unwrap();
        let (lines, problems) =
            health_in(data.path(), bin.path().as_os_str(), tmrw_config::Lang::En);
        assert_eq!(
            lines,
            [format!(
                "Browser: {}",
                bin.path().join("chromium").display()
            )]
        );
        assert!(problems.is_empty());
    }

    /// A real capture, when this machine has a Chromium (in `PATH` or downloaded by tmrw);
    /// without one it says so and checks nothing.
    #[tokio::test]
    async fn a_page_is_captured_with_its_console_errors() {
        let Some(browser) = tmrw_config::Dirs::from_env()
            .ok()
            .and_then(|dirs| Browser::find(dirs.data()))
        else {
            eprintln!("skipped: no Chromium on this machine");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("page.html");
        std::fs::write(
            &page,
            "<html><body style='height:3000px'><h1>Capture</h1><script>console.error('boom')</script></body></html>",
        )
        .unwrap();
        let mut out = Vec::new();
        let url = format!("file://{}", page.display());
        let shots = Shot::plan(&dir.path().join("proof"), None, false);
        capture(&browser, &url, &shots, &mut out).await.unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("- boom"), "{text}");
        for shot in &shots {
            let png = std::fs::read(&shot.file).unwrap();
            assert_eq!(&png[1..4], b"PNG");
            let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
            let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
            assert_eq!(width, shot.width);
            assert!(height >= 3000, "the whole page: {height}");
        }
    }
}

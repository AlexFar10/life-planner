//! Updates: once a day the app asks GitHub for the latest release, and installs it when the user says so. This is
//! the only place that goes online; nothing about the user or their data is sent. The work runs on a thread and
//! reports through a channel, so the window never waits.
//!
//! A download is used only if it comes from this project's releases over HTTPS and has the SHA-256 sum published
//! with it. The new version takes the place of the old one by renaming, and the old one is put back if that fails.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub const PROJECT_URL: &str = "https://github.com/AlexFar10/life-planner";
const LATEST_URL: &str = "https://api.github.com/repos/AlexFar10/life-planner/releases/latest";
const DOWNLOADS: &str = "https://github.com/AlexFar10/life-planner/releases/download/";
/// Far more than a release weighs; anything bigger is not one.
const MAX_BYTES: u64 = 200 * 1024 * 1024;
const MAX_TEXT: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    /// "0.4.0" or "v0.4.0"; anything else is not a version this app can follow.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().trim_start_matches('v').split('.').map(|n| n.parse().ok());
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// A release that can be installed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    file: String,
    url: String,
    sums_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// No answer, or one that makes no sense.
    Offline,
    /// What was downloaded is not what was published.
    Damaged,
    /// The new version could not take the place of the old one.
    NotInstalled,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    /// Parts of a hundred.
    Downloading(u8),
    Installing,
    /// In place; the app closes and the new version opens.
    Installed,
    Failed(Problem),
}

/// What gets replaced: the `.app` bundle on macOS, the folder of `planner.exe` on Windows. `None` when the app runs
/// from somewhere it cannot replace itself (built from source, or opened from the disk image).
pub fn install_place(exe: &Path) -> Option<PathBuf> {
    if exe.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return None;
    }
    let place = if cfg!(target_os = "macos") {
        let bundle = exe.ancestors().nth(3)?;
        (bundle.extension()? == "app" && !bundle.starts_with("/Volumes")).then(|| bundle.to_path_buf())?
    } else if cfg!(windows) {
        let dir = exe.parent()?;
        // Next to the MCP server, as in the archive; a build folder has cargo's own files.
        (dir.join("planner-mcp.exe").is_file() && !dir.join(".cargo-lock").exists()).then(|| dir.to_path_buf())?
    } else {
        return None;
    };
    Some(place)
}

/// The ending of the file made for this system.
fn wanted_ending() -> &'static str {
    if cfg!(windows) {
        "-windows-x64.zip"
    } else {
        "-macos-apple-silicon.dmg"
    }
}

/// Reads GitHub's answer. `Ok(None)` when there is nothing newer for this system.
fn read_release(json: &str, ending: &str, current: Version) -> Result<Option<Release>, Problem> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|_| Problem::Offline)?;
    let version = value["tag_name"].as_str().and_then(Version::parse);
    let version = version.ok_or(Problem::Offline)?;
    if version <= current {
        return Ok(None);
    }
    let assets = value["assets"].as_array().ok_or(Problem::Offline)?;
    let find = |wanted: &dyn Fn(&str) -> bool| {
        assets.iter().find_map(|a| {
            let (name, url) = (a["name"].as_str()?, a["browser_download_url"].as_str()?);
            // Only what this project published, whatever the answer says.
            (wanted(name) && url.starts_with(DOWNLOADS)).then(|| (name.to_string(), url.to_string()))
        })
    };
    let file = find(&|name| name.ends_with(ending));
    let sums = find(&|name| name == "SHA256SUMS.txt");
    Ok(file.zip(sums).map(|((file, url), (_, sums_url))| Release {
        version,
        file,
        url,
        sums_url,
    }))
}

/// The sum of `file` in the text of `sha256sum`.
fn sum_of<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        (name.trim_start_matches([' ', '*']) == file && sum.len() == 64).then_some(sum)
    })
}

fn agent(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    // The system's own TLS and certificates.
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(timeout))
        .user_agent("life-planner")
        .tls_config(tls)
        .build()
        .new_agent()
}

fn get_text(url: &str) -> Result<String, Problem> {
    let mut answer = agent(Duration::from_secs(20))
        .get(url)
        .call()
        .map_err(|_| Problem::Offline)?;
    let text = answer.body_mut().with_config().limit(MAX_TEXT).read_to_string();
    text.map_err(|_| Problem::Offline)
}

pub fn check(current: Version) -> Result<Option<Release>, Problem> {
    read_release(&get_text(LATEST_URL)?, wanted_ending(), current)
}

/// Copies `from` to `to`, telling how far it is, and returns the SHA-256 sum of what was written.
fn copy_with_sum(from: &mut dyn Read, to: &Path, total: u64, tell: &dyn Fn(u8)) -> std::io::Result<String> {
    use std::io::Write;
    let mut out = std::fs::File::create(to)?;
    let (mut sum, mut done, mut told) = (Sha256::new(), 0u64, 0u8);
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let n = from.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        out.write_all(&chunk[..n])?;
        sum.update(&chunk[..n]);
        done += n as u64;
        let percent = (done * 100).checked_div(total).unwrap_or(0).min(100) as u8;
        if percent > told {
            told = percent;
            tell(percent);
        }
    }
    out.sync_all()?;
    Ok(sum.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn download(release: &Release, dir: &Path, tell: &dyn Fn(u8)) -> Result<PathBuf, Problem> {
    let sums = get_text(&release.sums_url)?;
    let expected = sum_of(&sums, &release.file).ok_or(Problem::Damaged)?;
    let answer = agent(Duration::from_secs(15 * 60)).get(&release.url).call();
    let mut answer = answer.map_err(|_| Problem::Offline)?;
    let total = answer.body().content_length().unwrap_or(0);
    let mut body = answer.body_mut().with_config().limit(MAX_BYTES).reader();
    // A name of our own: the published one is only compared, never used as a path.
    let path = dir.join(if cfg!(windows) { "update.zip" } else { "update.dmg" });
    let sum = copy_with_sum(&mut body, &path, total, tell).map_err(|_| Problem::Offline)?;
    if !sum.eq_ignore_ascii_case(expected) {
        return Err(Problem::Damaged);
    }
    Ok(path)
}

fn run(command: &mut Command) -> std::io::Result<()> {
    let out = command.output()?;
    if out.status.success() {
        return Ok(());
    }
    Err(std::io::Error::other(String::from_utf8_lossy(&out.stderr).into_owned()))
}

/// Where the old version waits while the new one takes its place.
fn old_name(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.old"))
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(_) => Ok(()),
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
    }
}

/// Puts each new file or folder in the place of the old one. When one cannot be, all are put back as they were.
fn swap(pairs: &[(PathBuf, PathBuf)]) -> std::io::Result<()> {
    for (n, (new, place)) in pairs.iter().enumerate() {
        let old = old_name(place);
        let step = remove(&old).and_then(|()| std::fs::rename(place, &old)).and_then(|()| {
            std::fs::rename(new, place).inspect_err(|_| {
                let _ = std::fs::rename(&old, place);
            })
        });
        if let Err(e) = step {
            for (_, place) in &pairs[..n] {
                let _ = remove(place).and_then(|()| std::fs::rename(old_name(place), place));
            }
            return Err(e);
        }
    }
    Ok(())
}

/// The bundle inside a disk image, copied beside the installed one and then swapped with it.
fn install_macos(image: &Path, bundle: &Path) -> std::io::Result<()> {
    let mount = image.with_file_name("mount");
    std::fs::create_dir_all(&mount)?;
    run(Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-quiet", "-mountpoint"])
        .args([&mount, &image.to_path_buf()]))?;
    let fresh = bundle.with_file_name(".life-planner-new.app");
    let copied = (|| {
        let app = std::fs::read_dir(&mount)?
            .flatten()
            .map(|entry| entry.path())
            .find(|p| p.extension().is_some_and(|e| e == "app") && p.is_dir());
        let app = app.ok_or_else(|| std::io::Error::other("no app in the disk image"))?;
        remove(&fresh)?;
        run(Command::new("/usr/bin/ditto").args([&app, &fresh]))?;
        run(Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&fresh))
    })();
    let _ = run(Command::new("/usr/bin/hdiutil").args(["detach", "-quiet"]).arg(&mount));
    let installed = copied.and_then(|()| swap(&[(fresh.clone(), bundle.to_path_buf())]));
    if installed.is_err() {
        let _ = remove(&fresh);
    } else {
        let _ = remove(&old_name(bundle));
    }
    installed
}

/// Both programs from the archive. A running program cannot be overwritten on Windows, but it can be renamed.
fn install_windows(archive: &Path, dir: &Path) -> std::io::Result<()> {
    let fresh = dir.join(".life-planner-new");
    remove(&fresh)?;
    std::fs::create_dir_all(&fresh)?;
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let tar = Path::new(&system).join("System32").join("tar.exe");
    let done = run(Command::new(tar).arg("-xf").arg(archive).arg("-C").arg(&fresh)).and_then(|()| {
        let pairs = ["planner-mcp.exe", "planner.exe"].map(|f| (fresh.join(f), dir.join(f)));
        if pairs.iter().any(|(new, _)| !new.is_file()) {
            return Err(std::io::Error::other("the archive is not complete"));
        }
        swap(&pairs)
    });
    let _ = remove(&fresh);
    done
}

fn install(release: &Release, place: &Path, tell: &dyn Fn(State)) -> Result<(), Problem> {
    let dir = tempfile::tempdir().map_err(|_| Problem::NotInstalled)?;
    let file = download(release, dir.path(), &|percent| tell(State::Downloading(percent)))?;
    tell(State::Installing);
    let done = if cfg!(windows) {
        install_windows(&file, place)
    } else {
        install_macos(&file, place)
    };
    done.map_err(|e| {
        eprintln!("update: {e}");
        Problem::NotInstalled
    })
}

/// Opens the new version once this one has closed.
fn relaunch(place: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        return Command::new(place.join("planner.exe")).spawn().map(drop);
    }
    // The path goes in as an argument, never as part of the script.
    Command::new("/bin/sh")
        .args([
            "-c",
            "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; open \"$2\"",
            "sh",
        ])
        .arg(std::process::id().to_string())
        .arg(place)
        .spawn()
        .map(drop)
}

/// The state shown on the screen, and the thread that changes it.
#[derive(Default)]
pub struct Updater {
    state: State,
    place: Option<PathBuf>,
    inbox: Option<Receiver<State>>,
}

impl Updater {
    /// For the running program. What an earlier update left behind is cleaned up.
    pub fn here() -> Self {
        let place = std::env::current_exe().ok().and_then(|exe| install_place(&exe));
        if let (true, Some(dir)) = (cfg!(windows), &place) {
            for file in ["planner.exe", "planner-mcp.exe"] {
                let _ = remove(&old_name(&dir.join(file)));
            }
        }
        Self {
            place,
            ..Default::default()
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Whether this copy of the app can replace itself.
    pub fn can_install(&self) -> bool {
        self.place.is_some()
    }

    pub fn busy(&self) -> bool {
        matches!(
            self.state,
            State::Checking | State::Downloading(_) | State::Installing | State::Installed
        )
    }

    #[cfg(test)]
    pub fn set_for_test(&mut self, state: State, place: Option<PathBuf>) {
        (self.state, self.place) = (state, place);
    }

    fn work(&mut self, ctx: &egui::Context, first: State, job: impl FnOnce(&dyn Fn(State)) + Send + 'static) {
        if self.busy() {
            return;
        }
        let (out, inbox): (Sender<State>, _) = channel();
        self.state = first;
        self.inbox = Some(inbox);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            job(&|state| {
                let _ = out.send(state);
                ctx.request_repaint();
            });
        });
    }

    pub fn check(&mut self, ctx: &egui::Context) {
        self.work(ctx, State::Checking, |tell| {
            tell(match check(Version::current()) {
                Ok(Some(release)) => State::Available(release),
                Ok(None) => State::UpToDate,
                Err(problem) => State::Failed(problem),
            });
        });
    }

    pub fn install(&mut self, ctx: &egui::Context) {
        let (State::Available(release), Some(place)) = (self.state.clone(), self.place.clone()) else {
            return;
        };
        self.work(ctx, State::Downloading(0), move |tell| {
            tell(match install(&release, &place, tell) {
                Ok(()) => State::Installed,
                Err(problem) => State::Failed(problem),
            });
        });
    }

    /// Takes in what the thread said. Returns true once, when the new version is in place and the app should close.
    pub fn poll(&mut self) -> bool {
        let Some(inbox) = &self.inbox else { return false };
        let mut finished = false;
        while let Ok(state) = inbox.try_recv() {
            finished |= state == State::Installed;
            self.state = state;
        }
        if finished {
            self.inbox = None;
            if let Some(place) = &self.place {
                if let Err(e) = relaunch(place) {
                    eprintln!("update: {e}");
                }
            }
        }
        finished
    }
}

#[cfg(test)]
pub fn release_for_test(version: &str) -> Release {
    Release {
        version: Version::parse(version).unwrap(),
        file: String::new(),
        url: String::new(),
        sums_url: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        let v = |t: &str| Version::parse(t);
        assert!(v("v0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.0"));
        assert_eq!(v("v0.4.0").unwrap().to_string(), "0.4.0");
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "latest", "1.2.3-beta"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert_ne!(Version::current(), Version(0, 0, 0));
    }

    fn answer(tag: &str, base: &str) -> String {
        let asset = |name: &str| format!(r#"{{"name":"{name}","browser_download_url":"{base}{tag}/{name}"}}"#);
        format!(
            r#"{{"tag_name":"{tag}","assets":[{},{},{}]}}"#,
            asset("Life-Planner-9.0.0-macos-apple-silicon.dmg"),
            asset("Life-Planner-9.0.0-windows-x64.zip"),
            asset("SHA256SUMS.txt")
        )
    }

    #[test]
    fn only_a_newer_release_of_this_project_is_offered() {
        let read = |json: &str| read_release(json, ".dmg", Version(1, 0, 0));
        let found = read(&answer("v9.0.0", DOWNLOADS)).unwrap().unwrap();
        assert_eq!(found.version, Version(9, 0, 0));
        assert!(found.url.ends_with(".dmg"));
        assert_eq!(read(&answer("v1.0.0", DOWNLOADS)), Ok(None));
        assert_eq!(read(&answer("v0.9.0", DOWNLOADS)), Ok(None));
        for elsewhere in [
            "https://example.org/",
            "http://github.com/AlexFar10/life-planner/releases/download/",
            "https://github.com/AlexFar10/life-planner.evil/releases/download/",
        ] {
            assert_eq!(read(&answer("v9.0.0", elsewhere)), Ok(None), "{elsewhere}");
        }
        assert_eq!(read("not json"), Err(Problem::Offline));
        assert_eq!(read(r#"{"message":"Not Found"}"#), Err(Problem::Offline));
    }

    #[test]
    fn the_sum_is_the_one_of_that_very_file() {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let sums = format!("{a}  x.dmg\n{b} *y.zip\nshort  z.zip\n");
        assert_eq!(sum_of(&sums, "x.dmg"), Some(a.as_str()));
        assert_eq!(sum_of(&sums, "y.zip"), Some(b.as_str()));
        assert_eq!(sum_of(&sums, "z.zip"), None);
        assert_eq!(sum_of(&sums, "dmg"), None);
    }

    #[test]
    fn a_copy_tells_its_sum_and_how_far_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let told = std::cell::RefCell::new(Vec::new());
        let sum = copy_with_sum(&mut &b"abc"[..], &dir.path().join("f"), 3, &|p| {
            told.borrow_mut().push(p)
        })
        .unwrap();
        assert_eq!(sum, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(*told.borrow(), [100]);
    }

    #[test]
    fn a_swap_that_fails_leaves_everything_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        let read = |n: &str| std::fs::read_to_string(at(n)).unwrap();
        for (name, text) in [("one", "old 1"), ("two", "old 2"), ("new1", "new 1")] {
            std::fs::write(at(name), text).unwrap();
        }
        let pairs = [(at("new1"), at("one")), (at("missing"), at("two"))];
        assert!(swap(&pairs).is_err());
        assert_eq!((read("one"), read("two")), ("old 1".into(), "old 2".into()));

        std::fs::write(at("new1"), "new 1").unwrap();
        std::fs::write(at("new2"), "new 2").unwrap();
        swap(&[(at("new1"), at("one")), (at("new2"), at("two"))]).unwrap();
        assert_eq!((read("one"), read("two")), ("new 1".into(), "new 2".into()));
    }

    #[test]
    fn a_build_or_a_disk_image_is_never_replaced() {
        assert_eq!(install_place(Path::new("/src/target/debug/planner")), None);
        if cfg!(target_os = "macos") {
            let exe = |b: &str| PathBuf::from(b).join("Contents/MacOS/planner");
            let place = |b: &str| install_place(&exe(b));
            assert_eq!(place("/Applications/X.app"), Some("/Applications/X.app".into()));
            assert_eq!(place("/Volumes/Life Planner/X.app"), None);
            assert_eq!(place("/private/var/folders/a/AppTranslocation/b/d/X.app"), None);
        }
    }

    /// The whole installation, from a real disk image to the bundle in its place.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_disk_image_replaces_the_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = |root: &Path, text: &str| {
            let app = root.join("Life Planner.app");
            let bin = app.join("Contents/MacOS");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::copy("/usr/bin/true", bin.join("planner")).unwrap();
            std::fs::write(
                app.join("Contents/Info.plist"),
                format!("<plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>planner</string><key>CFBundleIdentifier</key><string>{text}</string></dict></plist>"),
            )
            .unwrap();
            run(Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .arg(&app))
            .unwrap();
            app
        };
        let (stage, apps) = (dir.path().join("stage"), dir.path().join("Applications"));
        bundle(&stage, "new");
        let installed = bundle(&apps, "old");
        let image = dir.path().join("update.dmg");
        run(Command::new("/usr/bin/hdiutil")
            .args(["create", "-quiet", "-srcfolder"])
            .args([&stage, &image]))
        .unwrap();
        install_macos(&image, &installed).unwrap();
        let plist = std::fs::read_to_string(installed.join("Contents/Info.plist")).unwrap();
        assert!(plist.contains("new"));
        assert_eq!(std::fs::read_dir(&apps).unwrap().count(), 1, "nothing is left behind");

        // A damaged image changes nothing.
        std::fs::write(&image, "not an image").unwrap();
        assert!(install_macos(&image, &installed).is_err());
        assert!(installed.join("Contents/MacOS/planner").is_file());
    }
}

//! The versions of Rastrum that projects are pinned to (`[project] rastrum`
//! in `rastrum.toml`), side by side.
//!
//! A project pinned to a version is engraved by that version: its engraver,
//! its fonts and its Typst. Rastrum reads no file with the meaning it had in
//! an older version. When a project is for another version, this one fetches
//! that release, keeps it, and has it do the work:
//!
//! - the command line runs it with the same arguments ([`hand_over`]);
//! - the language server passes it the messages about the project's files
//!   (`lsp_versions`);
//! - the desktop editor asks it for pages and problems (`engine`).
//!
//! Releases are kept in `versions/<version>/` in Rastrum's data folder.
//! Their files are named as `scripts/system-name.sh` and
//! `scripts/package-program.sh` name them; `rastrum-install` reads the same.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use crate::Args;

/// This version.
pub const OWN: &str = env!("CARGO_PKG_VERSION");

/// The last version that refuses a `rastrum.toml` with a pin in it.
const BEFORE_PINS: Version = (0, 1, 0);

const RELEASES: &str = "https://github.com/fenneltheloon/rastrum/releases";
const LIST: &str = "https://api.github.com/repos/fenneltheloon/rastrum/releases?per_page=100";

/// Set for a version that another one runs for a project, to the project's
/// pin: it does the work itself.
const HANDED_OVER: &str = "RASTRUM_HANDED_OVER";

type Version = (u64, u64, u64);

fn parse(version: &str) -> Option<Version> {
    let mut it = version.split('.').map(|n| if n.chars().all(|c| c.is_ascii_digit()) { n.parse().ok() } else { None });
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

/// Whether a pin is a version, or the start of one.
pub fn is_pin(pin: &str) -> bool {
    let numbers: Vec<&str> = pin.split('.').collect();
    numbers.len() <= 3 && numbers.iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Whether `version` is one that `pin` asks for: `0.1` takes every `0.1.x`.
pub fn matches(pin: &str, version: &str) -> bool {
    let (mut numbers, version) = (pin.split('.'), version.split(['-', '+']).next().unwrap_or_default());
    let mut have = version.split('.');
    numbers.all(|n| have.next() == Some(n))
}

/// The version a `rastrum.toml` pins its project to. It is found even when
/// this version does not know everything else in the file.
pub fn pin_in(text: &str) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    table.get("project")?.get("rastrum")?.as_str().map(str::to_string)
}

/// The nearest `rastrum.toml` at or above `dir`, and its pin.
pub fn pin_of(dir: &Path) -> Option<(PathBuf, String)> {
    let config = crate::config_file(dir)?;
    let pin = pin_in(&std::fs::read_to_string(&config).ok()?)?;
    Some((config, pin))
}

/// Whether every version that a pin takes is newer than this one.
pub fn newer(pin: &str) -> bool {
    let numbers = |v: &str| -> Vec<u64> { v.split(['.', '-', '+']).map_while(|n| n.parse().ok()).take(3).collect() };
    let (pin, own) = (numbers(pin), numbers(OWN));
    pin[..] > own[..pin.len().min(own.len())]
}

/// The pin of the project a file is in, if another program has to do the
/// work for it: another version, or this one with its own Typst when this
/// process typesets with an installed one.
pub fn elsewhere(path: &Path) -> Option<String> {
    if handed_over() || cfg!(target_family = "wasm") {
        return None;
    }
    let (_, pin) = pin_of(folder(path))?;
    (is_pin(&pin) && !own_will_do(&pin)).then_some(pin)
}

fn own_will_do(pin: &str) -> bool {
    matches(pin, OWN) && (!crate::external::active() || crate::external::asked_for())
}

fn folder(path: &Path) -> &Path {
    path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// The pin that another version runs this one for. The programs that this one
/// runs (an editor, say) do not inherit it.
fn handed() -> Option<&'static str> {
    static PIN: OnceLock<Option<String>> = OnceLock::new();
    let pin = PIN.get_or_init(|| {
        let pin = std::env::var(HANDED_OVER).ok();
        if pin.is_some() {
            // First thing in `main`, before there are other threads.
            std::env::remove_var(HANDED_OVER);
        }
        pin
    });
    pin.as_deref()
}

/// Whether another version runs this one.
pub fn handed_over() -> bool {
    handed().is_some()
}

/// Whether this version is one that `pin` asks for, or was chosen for it.
pub fn right_for(pin: &str) -> bool {
    matches(pin, OWN) || handed() == Some(pin)
}

/// A program of the version that a project is for.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub version: String,
    pub program: PathBuf,
}

impl Installed {
    /// Run it for a project: with its own Typst, whatever is installed.
    pub fn command(&self, pin: &str) -> Command {
        let mut c = Command::new(&self.program);
        c.env(HANDED_OVER, pin).env_remove("RASTRUM_TYPST");
        c
    }
}

/// Where the versions are kept: `RASTRUM_VERSIONS`, else in the system's
/// folder for the data of programs.
pub fn dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = env("RASTRUM_VERSIONS") {
        return Some(d);
    }
    let data = if cfg!(target_os = "windows") {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    data.map(|d| d.join("rastrum").join("versions"))
}

fn program_name() -> &'static str {
    if cfg!(windows) { "rastrum.exe" } else { "rastrum" }
}

/// The versions that were fetched, the newest first.
pub fn installed() -> Vec<Installed> {
    let entries = dir().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten();
    let mut all: Vec<(Version, Installed)> = entries
        .filter_map(|e| {
            let version = e.file_name().to_str()?.to_string();
            let program = e.path().join(program_name());
            program.is_file().then_some(())?;
            Some((parse(&version)?, Installed { version, program }))
        })
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().map(|(_, i)| i).collect()
}

/// The newest program here that `pin` takes, if it need not be fetched.
pub fn find(pin: &str) -> Option<Installed> {
    // This one, when only its Typst was the matter.
    let own = std::env::current_exe().ok().filter(|_| cfg!(feature = "embed-typst") && matches(pin, OWN));
    own.map(|program| Installed { version: OWN.into(), program }).or_else(|| installed().into_iter().find(|i| matches(pin, &i.version)))
}

/// The program for `pin`: fetched, if it is not here. `log` hears of it
/// before anything is downloaded.
pub fn get(pin: &str, log: &dyn Fn(String)) -> Result<Installed, String> {
    find(pin).map_or_else(|| fetch(pin, log), Ok)
}

/// Download the newest release that `pin` takes.
pub fn fetch(pin: &str, log: &dyn Fn(String)) -> Result<Installed, String> {
    if !is_pin(pin) {
        return Err(format!("`{pin}` is not a version, such as `{OWN}`, or the start of one"));
    }
    let system = system().ok_or("releases have no program for this system")?;
    let base = std::env::var("RASTRUM_RELEASES").ok().filter(|u| !u.is_empty()).map_or_else(|| RELEASES.into(), |u| u.trim_end_matches('/').to_string());
    let store = dir().ok_or("there is no folder to keep it in: set RASTRUM_VERSIONS to one")?;
    // Beside where it goes, so that it can be moved there in one step:
    // another rastrum may be looking, or fetching the same.
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let work = store.join(format!(".fetch-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    let result = fetch_to(pin, system, &base, &store, &work, log);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn fetch_to(pin: &str, system: &str, base: &str, store: &Path, work: &Path, log: &dyn Fn(String)) -> Result<Installed, String> {
    let version = if parse(pin).is_some() { pin.to_string() } else { newest(pin, base, work)? };
    if parse(&version).is_some_and(|v| v <= BEFORE_PINS) {
        return Err(format!("Rastrum {version} came out before projects could be pinned, and refuses a rastrum.toml with a pin in it"));
    }
    let sums = work.join("SHA256SUMS.txt");
    download(&format!("{base}/download/v{version}/SHA256SUMS.txt"), &sums).map_err(|e| format!("there may be no release {version}: {e}"))?;
    let text = std::fs::read_to_string(&sums).map_err(|e| format!("cannot read {}: {e}", sums.display()))?;
    let name = format!("rastrum-cli-{version}-{system}");
    let archive = format!("{name}{}", if cfg!(windows) { ".zip" } else { ".tar.gz" });
    let sum = text.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, n)| n.trim().trim_start_matches('*') == archive).map(|(s, _)| s.to_ascii_lowercase());
    let sum = sum.ok_or_else(|| format!("release {version} has no program for this system ({archive})"))?;
    log(format!("fetching Rastrum {version}"));
    let file = work.join(&archive);
    download(&format!("{base}/download/v{version}/{archive}"), &file)?;
    let data = std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    if format!("{:x}", Sha256::digest(&data)) != sum {
        return Err(format!("the download of {archive} is damaged (its checksum is wrong): try again"));
    }
    unpack(&file, work)?;
    let unpacked = work.join(&name);
    let program = unpacked.join(program_name());
    let says = Command::new(&program).arg("--version").stdin(Stdio::null()).output().map_err(|e| format!("Rastrum {version} does not run on this system: {e}"))?;
    if String::from_utf8_lossy(&says.stdout).trim() != format!("rastrum {version}") {
        return Err(format!("Rastrum {version} does not run on this system"));
    }
    let kept = store.join(&version);
    if let Err(e) = std::fs::rename(&unpacked, &kept) {
        // Another rastrum was quicker, or half a version is in the way.
        if !kept.join(program_name()).is_file() {
            let _ = std::fs::remove_dir_all(&kept);
            std::fs::rename(&unpacked, &kept).map_err(|_| format!("cannot write {}: {e}", kept.display()))?;
        }
    }
    Ok(Installed { program: kept.join(program_name()), version })
}

/// The newest release that starts as `pin` does.
fn newest(pin: &str, base: &str, work: &Path) -> Result<String, String> {
    if base != RELEASES {
        return Err(format!("write the whole version: {base} has no list of releases to find the newest {pin} in"));
    }
    let list = work.join("releases.json");
    download(LIST, &list)?;
    let list: serde_json::Value = std::fs::read(&list).ok().and_then(|t| serde_json::from_slice(&t).ok()).ok_or("cannot read the list of releases")?;
    newest_of(pin, &list).ok_or_else(|| format!("there is no release {pin}"))
}

fn newest_of(pin: &str, releases: &serde_json::Value) -> Option<String> {
    let tags = releases.as_array()?.iter().filter(|r| r["draft"] != true && r["prerelease"] != true).filter_map(|r| r["tag_name"].as_str()?.strip_prefix('v'));
    tags.filter(|v| matches(pin, v)).filter_map(|v| Some((parse(v)?, v.to_string()))).max().map(|(_, v)| v)
}

/// This system's name in the files of a release (`scripts/system-name.sh`).
fn system() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("macos", "aarch64") => "macos-apple-silicon",
        ("macos", "x86_64") => "macos-intel",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => return None,
    })
}

/// Download `url` to the file `to` with curl (part of Windows and macOS) or
/// wget.
pub fn download(url: &str, to: &Path) -> Result<(), String> {
    let tools: [(&str, &[&str]); 2] = [("curl", &["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--connect-timeout", "30", "--output"]), ("wget", &["-nv", "-t", "3", "-T", "30", "-O"])];
    for (tool, args) in tools {
        let out = match Command::new(tool).args(args).arg(to).arg(url).stdin(Stdio::null()).output() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("cannot run {tool}: {e}")),
            Ok(out) => out,
        };
        if out.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&out.stderr);
        let why = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no connection?").trim();
        return Err(format!("cannot download {}: {why}", url.rsplit('/').next().unwrap_or(url)));
    }
    Err("downloading needs `curl` or `wget`, and neither was found on PATH".into())
}

/// Unpack a `.tar.gz` or a `.zip` into a folder.
pub fn unpack(archive: &Path, to: &Path) -> Result<(), String> {
    // Windows' own tar reads zip files; one from Git, which may come first
    // on PATH, does not.
    let tar = match std::env::var_os("SystemRoot").filter(|_| cfg!(windows)) {
        Some(root) => PathBuf::from(root).join("System32").join("tar.exe"),
        None => PathBuf::from("tar"),
    };
    let out = Command::new(tar).arg("-xf").arg(archive).arg("-C").arg(to).stdin(Stdio::null()).output().map_err(|e| format!("cannot run tar: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("cannot unpack {}: {}", archive.display(), String::from_utf8_lossy(&out.stderr).trim()))
}

/// Commands that are not about one project's music, or that change its pin.
const OWN_COMMANDS: &[&str] = &["new", "migrate", "lsp", "session", "mdbook", "version", "versions", "fonts", "help"];

/// Have the version that a project is pinned to run this command line, if
/// that is another one. `args` is what this version read of it: nothing, if
/// it does not know an option that the other may know.
pub fn hand_over(args: Option<&Args>, argv: &[String]) -> Option<ExitCode> {
    if handed_over() || cfg!(target_family = "wasm") {
        return None;
    }
    let cmd = args.map(|a| a.cmd.clone()).or_else(|| argv.iter().find(|a| !a.starts_with('-')).cloned())?;
    if OWN_COMMANDS.contains(&cmd.as_str()) || argv.iter().any(|a| a == "--any-version") {
        return None;
    }
    let file = match args {
        Some(a) => a.input.clone().or_else(|| a.inputs.first().cloned()),
        None => argv.iter().map(PathBuf::from).find(|a| a.extension().is_some_and(|e| e == "ras" || e == "typ")),
    };
    let (config, pin) = pin_of(file.as_deref().map_or(Path::new("."), folder))?;
    if !is_pin(&pin) || own_will_do(&pin) {
        return None;
    }
    let log = |what: String| eprintln!("{what}, which {} asks for", config.display());
    match get(&pin, &log) {
        Ok(version) => Some(run(&version, &pin, argv)),
        // The right version, only with another Typst than its own.
        Err(e) if matches(&pin, OWN) => {
            eprintln!("warning: this rastrum typesets with an installed Typst, and Rastrum {pin} with its own cannot be fetched ({e}): the pages may differ");
            None
        }
        Err(e) => {
            crate::print_error(&format!("{}: {}", config.display(), cannot_get(&pin, &e)));
            eprintln!("help: `--any-version` uses this version for once, and `rastrum migrate` moves the project to it");
            Some(ExitCode::FAILURE)
        }
    }
}

/// What to say when the version that a project is for cannot be had.
pub fn cannot_get(pin: &str, why: &str) -> String {
    format!("this project is for Rastrum {pin}, which cannot be fetched ({why}); this is Rastrum {OWN}, which may engrave it differently")
}

/// What to say of a project for another version.
pub fn mismatch(pin: &str) -> String {
    format!("this project is for Rastrum {pin}, and this is Rastrum {OWN}, which may engrave it differently")
}

#[cfg(unix)]
fn run(version: &Installed, pin: &str, argv: &[String]) -> ExitCode {
    use std::os::unix::process::CommandExt;
    // In place of this process: signals and the exit code are its own.
    let e = version.command(pin).args(argv).exec();
    crate::print_error(&format!("cannot run {}: {e}", version.program.display()));
    ExitCode::FAILURE
}

#[cfg(not(unix))]
fn run(version: &Installed, pin: &str, argv: &[String]) -> ExitCode {
    match version.command(pin).args(argv).status() {
        Ok(s) => s.code().map_or(ExitCode::FAILURE, |c| ExitCode::from(c.clamp(0, 255) as u8)),
        Err(e) => {
            crate::print_error(&format!("cannot run {}: {e}", version.program.display()));
            ExitCode::FAILURE
        }
    }
}

/// `rastrum versions`: list, fetch and remove them.
pub fn command(action: &Action) -> Result<(), String> {
    match action {
        Action::List => {
            let here = std::env::current_dir().ok().and_then(|d| pin_of(&d));
            println!("{OWN}  (this one)");
            for i in installed() {
                println!("{}  {}", i.version, i.program.display());
            }
            if let Some((config, pin)) = here {
                println!("\n{} asks for {pin}", config.display());
            }
            Ok(())
        }
        Action::Fetch(version) => {
            let pin = match version {
                Some(v) => v.clone(),
                None => pin_of(Path::new(".")).ok_or("name a version, or pin this project to one in its rastrum.toml")?.1,
            };
            if version.is_none() && own_will_do(&pin) {
                eprintln!("this is Rastrum {OWN}, which the project asks for");
                return Ok(());
            }
            // A whole version that is here cannot have changed.
            let got = match installed().into_iter().find(|i| i.version == pin) {
                Some(i) => i,
                None => fetch(&pin, &|what| eprintln!("{what}"))?,
            };
            eprintln!("Rastrum {} is in {}", got.version, got.program.display());
            Ok(())
        }
        Action::Remove(version) => {
            let found = installed().into_iter().find(|i| i.version == *version).ok_or_else(|| format!("Rastrum {version} was not fetched; `rastrum versions` lists those that were"))?;
            let folder = folder(&found.program);
            std::fs::remove_dir_all(folder).map_err(|e| format!("cannot remove {}: {e}", folder.display()))?;
            eprintln!("removed {}", folder.display());
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Action {
    #[default]
    List,
    /// A version, or the one this folder's project asks for.
    Fetch(Option<String>),
    Remove(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_pin_takes_the_versions_that_start_with_it() {
        assert!(matches("0.1", "0.1.0") && matches("0.1.0", "0.1.0") && matches("0", "0.12.3"));
        assert!(!matches("0.1", "0.12.0") && !matches("0.1.1", "0.1.10") && !matches("0.1.0", "0.1"));
        assert!(is_pin("1") && is_pin("0.1.0"));
        assert!(!is_pin("latest") && !is_pin("0.1.") && !is_pin("0.1.0.0") && !is_pin("../0") && !is_pin(""));
    }

    /// From a file that has more in it than this version knows.
    #[test]
    fn the_pin_is_read_from_a_file_for_another_version() {
        assert_eq!(pin_in("[project]\nrastrum = \"9.1\"\nnews = 1\n[more]\nx = 2\n").as_deref(), Some("9.1"));
        assert_eq!(pin_in("[project]\nmain = \"a.ras\"\n"), None);
        assert_eq!(pin_in("[project\n"), None);
    }

    #[test]
    fn the_newest_release_is_by_number() {
        let list = json!([{ "tag_name": "v0.2.9" }, { "tag_name": "v0.2.10" }, { "tag_name": "v0.2.11", "prerelease": true }, { "tag_name": "v0.3.0" }, { "tag_name": "v0.2.12-rc1" }]);
        assert_eq!(newest_of("0.2", &list).as_deref(), Some("0.2.10"));
        assert_eq!(newest_of("0", &list).as_deref(), Some("0.3.0"));
        assert_eq!(newest_of("1", &list), None);
    }

    /// From releases in a folder, which curl reads as well.
    #[cfg(unix)]
    #[test]
    fn fetches_a_release_once_and_refuses_a_damaged_one() {
        use std::os::unix::fs::PermissionsExt;
        let Some(system) = system() else { return };
        let dir = std::env::temp_dir().join(format!("rastrum-versions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let name = format!("rastrum-cli-9.9.9-{system}");
        let release = dir.join("releases/download/v9.9.9");
        let store = dir.join("store");
        for d in [&release, &store, &dir.join(&name)] {
            std::fs::create_dir_all(d).unwrap();
        }
        let program = dir.join(&name).join("rastrum");
        std::fs::write(&program, "#!/bin/sh\necho rastrum 9.9.9\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let archive = release.join(format!("{name}.tar.gz"));
        assert!(Command::new("tar").arg("-czf").arg(&archive).arg("-C").arg(&dir).arg(&name).status().unwrap().success());
        let sums = |hash: String| std::fs::write(release.join("SHA256SUMS.txt"), format!("{hash}  {name}.tar.gz\n")).unwrap();
        let base = format!("file://{}", dir.join("releases").display());
        let fetch = |pin: &str| {
            let work = store.join(".fetch");
            let _ = std::fs::remove_dir_all(&work);
            std::fs::create_dir_all(&work).unwrap();
            fetch_to(pin, system, &base, &store, &work, &|_| {})
        };
        sums("0".repeat(64));
        assert!(fetch("9.9.9").unwrap_err().contains("checksum"));
        assert!(!store.join("9.9.9").exists());
        sums(format!("{:x}", Sha256::digest(std::fs::read(&archive).unwrap())));
        let got = fetch("9.9.9").unwrap();
        assert_eq!(got, Installed { version: "9.9.9".into(), program: store.join("9.9.9/rastrum") });
        // Again, as if two were at it at once.
        assert_eq!(fetch("9.9.9").unwrap(), got);
        assert!(fetch("9.9.8").unwrap_err().contains("no release 9.9.8"));
        assert!(fetch("0.1.0").unwrap_err().contains("before projects could be pinned"));
        assert!(fetch("9.9").unwrap_err().contains("whole version"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

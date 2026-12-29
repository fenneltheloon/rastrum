//! Installing the finished programs from the latest GitHub release, so that
//! nothing has to be compiled and neither Rust nor cargo is needed.
//!
//! The release's `SHA256SUMS.txt` says which files it has: their names hold
//! the version and the system (`scripts/system-name.sh`), so it is all that
//! is needed to find a program, download it and check it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

use crate::env::{self, Env};
use crate::exec;
use crate::plan::exe;

const RELEASES: &str = "https://github.com/fenneltheloon/rastrum/releases";

/// Where the releases are. `RASTRUM_RELEASES` names a copy of them, with the
/// same folders as GitHub's; `scripts/try-install.sh` tests with one.
pub fn releases() -> String {
    let set = std::env::var("RASTRUM_RELEASES").ok().filter(|u| !u.is_empty());
    set.map_or_else(|| RELEASES.into(), |u| u.trim_end_matches('/').to_string())
}

/// A finished program of a release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Command,
    /// `rastrum` without Typst in it.
    SlimCommand,
    DesktopEditor,
}

/// This system's name in the files of a release, or `None` when releases have
/// nothing for it. The same names as in `scripts/system-name.sh`.
pub fn system() -> Option<&'static str> {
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

impl Program {
    fn name(self) -> &'static str {
        match self {
            Program::Command => "rastrum-cli",
            Program::SlimCommand => "rastrum-cli-slim",
            Program::DesktopEditor => "rastrum-editor",
        }
    }

    fn ending(self, system: &str) -> &'static str {
        let windows = system.starts_with("windows");
        match self {
            Program::DesktopEditor if windows => "-setup.exe",
            Program::DesktopEditor if system.starts_with("macos") => ".dmg",
            Program::DesktopEditor => ".AppImage",
            _ if windows => ".zip",
            _ => ".tar.gz",
        }
    }

    /// Its file for `system`, for people to read.
    pub fn file(self, system: &str) -> String {
        format!("{}-…-{system}{}", self.name(), self.ending(system))
    }
}

/// A file listed in a release's `SHA256SUMS.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Listed {
    name: String,
    version: String,
    sha256: String,
}

fn find(sums: &str, program: Program, system: &str) -> Option<Listed> {
    let start = format!("{}-", program.name());
    let end = format!("-{system}{}", program.ending(system));
    sums.lines().find_map(|line| {
        let (sha256, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        let version = name.strip_prefix(&start)?.strip_suffix(&end)?;
        // `rastrum-cli-slim-0.2.0` starts with `rastrum-cli-` too.
        let sound = version.starts_with(|c: char| c.is_ascii_digit()) && version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c));
        let hash = sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit());
        (sound && hash).then(|| Listed { name: name.into(), version: version.into(), sha256: sha256.to_ascii_lowercase() })
    })
}

/// Where the desktop editor goes: an application on macOS and Windows, a
/// folder with a link to it from `bin` on Linux.
pub fn editor_dir(env: &Env) -> PathBuf {
    if cfg!(windows) {
        // Its installer decides this.
        env.local_data_dir().join("Rastrum")
    } else if cfg!(target_os = "macos") {
        let shared = Path::new("/Applications");
        let writable = Command::new("test").arg("-w").arg(shared).status().is_ok_and(|s| s.success());
        if writable { shared.join("Rastrum.app") } else { env.home.join("Applications/Rastrum.app") }
    } else {
        env.share_dir().join("desktop-editor")
    }
}

/// Download `program` from the latest release under `releases`, check it and
/// install it: a command as the file `dst`, the desktop editor as the folder.
pub fn install(env: &Env, releases: &str, program: Program, dst: &Path, log: &dyn Fn(String)) -> Result<(), String> {
    let system = system().ok_or("releases have no finished programs for this system: use --compile")?;
    // In the user's own folder: /tmp may not allow running programs.
    let work = env.share_dir().join(format!("download-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    let result = fetch(releases, program, system, &work, log).and_then(|file| match program {
        Program::DesktopEditor => install_editor(&file, &work, dst, log),
        _ => install_command(&file, &work, dst),
    });
    let _ = std::fs::remove_dir_all(&work);
    result.inspect(|()| log(format!("installed {}", dst.display())))
}

fn fetch(releases: &str, program: Program, system: &str, work: &Path, log: &dyn Fn(String)) -> Result<PathBuf, String> {
    let sums = work.join("SHA256SUMS.txt");
    exec::fetch(&format!("{releases}/latest/download/SHA256SUMS.txt"), &sums, log)?;
    let text = std::fs::read_to_string(&sums).map_err(|e| format!("cannot read {}: {e}", sums.display()))?;
    let listed = find(&text, program, system).ok_or_else(|| format!("the latest release has no {}: use --compile", program.file(system)))?;
    // By its version, not `latest`: a newer release may come out meanwhile.
    let file = work.join(&listed.name);
    exec::fetch(&format!("{releases}/download/v{}/{}", listed.version, listed.name), &file, log)?;
    let data = std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    if format!("{:x}", Sha256::digest(&data)) != listed.sha256 {
        return Err(format!("the download of {} is damaged (its checksum is wrong): try again", listed.name));
    }
    log(format!("version {}, checksum is right", listed.version));
    Ok(file)
}

fn install_command(archive: &Path, work: &Path, dst: &Path) -> Result<(), String> {
    let unpacked = work.join("unpacked");
    std::fs::create_dir(&unpacked).map_err(|e| e.to_string())?;
    // Windows' own tar reads zip files; one from Git, which may come first on
    // PATH, does not.
    let tar = match std::env::var_os("SystemRoot").filter(|_| cfg!(windows)) {
        Some(root) => PathBuf::from(root).join("System32").join("tar.exe"),
        None => env::which("tar").ok_or("unpacking needs `tar`, which was not found on PATH")?,
    };
    run(Command::new(tar).arg("-xf").arg(archive).arg("-C").arg(&unpacked))?;
    let name = exe("rastrum");
    let folders = std::fs::read_dir(&unpacked).map_err(|e| e.to_string())?;
    let program = folders.flatten().map(|f| f.path().join(&name)).find(|p| p.is_file()).ok_or_else(|| format!("there is no {name} in {}", archive.display()))?;
    // The system may be too old for it, or have another C library.
    if env::version_of(&program).is_none() {
        return Err("the release's rastrum does not run on this system: use --compile".into());
    }
    exec::replace_file(&program, dst)
}

#[cfg(windows)]
fn install_editor(setup: &Path, _work: &Path, _dst: &Path, _log: &dyn Fn(String)) -> Result<(), String> {
    run(Command::new(setup).arg("/S"))
}

#[cfg(target_os = "macos")]
fn install_editor(image: &Path, work: &Path, dst: &Path, _log: &dyn Fn(String)) -> Result<(), String> {
    let mounted = work.join("image");
    run(Command::new("hdiutil").args(["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint"]).arg(&mounted).arg(image))?;
    let new = beside(dst, "new");
    let copied = exec::make_parent(dst).and_then(|()| {
        let _ = std::fs::remove_dir_all(&new);
        // Unlike a plain copy, this keeps the signature valid.
        run(Command::new("ditto").arg(mounted.join("Rastrum.app")).arg(&new))
    });
    let _ = run(Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(&mounted));
    copied.and_then(|()| replace_dir(&new, dst)).inspect_err(|_| drop(std::fs::remove_dir_all(&new)))
}

/// Unpacked, an AppImage starts faster and does not need FUSE, which many
/// systems lack.
#[cfg(not(any(windows, target_os = "macos")))]
fn install_editor(image: &Path, work: &Path, dst: &Path, log: &dyn Fn(String)) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(image, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    log("unpacking it".into());
    run(Command::new(image).arg("--appimage-extract").current_dir(work))?;
    let unpacked = work.join("squashfs-root");
    if !unpacked.join("AppRun").exists() {
        return Err(format!("there is no program in {}", image.display()));
    }
    replace_dir(&unpacked, dst)
}

/// Put the folder `new` in the place of `dst`, which stays if that fails.
#[cfg(not(windows))]
fn replace_dir(new: &Path, dst: &Path) -> Result<(), String> {
    let old = beside(dst, "old");
    let _ = std::fs::remove_dir_all(&old);
    let had = dst.exists();
    if had {
        std::fs::rename(dst, &old).map_err(|e| format!("cannot replace {}: {e}", dst.display()))?;
    }
    if let Err(e) = std::fs::rename(new, dst) {
        if had {
            let _ = std::fs::rename(&old, dst);
        }
        return Err(format!("cannot write {}: {e}", dst.display()));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

#[cfg(not(windows))]
fn beside(dst: &Path, ending: &str) -> PathBuf {
    dst.with_file_name(format!(".{}.{ending}", dst.file_name().unwrap_or_default().to_string_lossy()))
}

fn run(command: &mut Command) -> Result<(), String> {
    let name = Path::new(command.get_program()).file_name().unwrap_or_default().to_string_lossy().to_string();
    let out = command.stdin(Stdio::null()).output().map_err(|e| format!("cannot run {name}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let why = err.lines().rev().find(|l| !l.trim().is_empty()).map(|l| format!(": {}", l.trim())).unwrap_or_default();
    Err(format!("{name} exited with {}{why}", out.status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_program_in_the_list() {
        let hash = "0123456789abcdef".repeat(4);
        let names = ["rastrum-cli-slim-0.2.0-linux-x64.tar.gz", "rastrum-cli-0.2.0-linux-x64.tar.gz", "rastrum-cli-0.2.0-windows-x64.zip", "rastrum-editor-0.2.0-linux-x64.deb", "rastrum-editor-0.2.0-linux-x64.AppImage", "rastrum-editor-0.2.0-macos-intel.dmg", "rastrum-editor-0.2.0-windows-arm64-setup.exe"];
        let sums: String = names.iter().map(|n| format!("{hash}  {n}\n")).collect();
        let name = |program, system| find(&sums, program, system).map(|l| { assert_eq!(l.version, "0.2.0"); l.name });
        assert_eq!(name(Program::Command, "linux-x64").as_deref(), Some(names[1]));
        assert_eq!(name(Program::SlimCommand, "linux-x64").as_deref(), Some(names[0]));
        assert_eq!(name(Program::Command, "windows-x64").as_deref(), Some(names[2]));
        assert_eq!(name(Program::DesktopEditor, "linux-x64").as_deref(), Some(names[4]));
        assert_eq!(name(Program::DesktopEditor, "macos-intel").as_deref(), Some(names[5]));
        assert_eq!(name(Program::DesktopEditor, "windows-arm64").as_deref(), Some(names[6]));
        assert_eq!(name(Program::Command, "macos-intel"), None);
        // v0.1.0 named its files otherwise, and a name must not leave its folder.
        assert_eq!(find(&format!("{hash}  rastrum-v0.1.0-x86_64-unknown-linux-gnu.tar.gz"), Program::Command, "linux-x64"), None);
        assert_eq!(find(&format!("{hash}  rastrum-cli-0/../../x-linux-x64.tar.gz"), Program::Command, "linux-x64"), None);
        assert_eq!(find("short  rastrum-cli-0.2.0-linux-x64.tar.gz", Program::Command, "linux-x64"), None);
    }

    /// From a release in a folder, which curl reads as well.
    #[cfg(unix)]
    #[test]
    fn installs_a_command_and_refuses_a_damaged_one() {
        use std::os::unix::fs::PermissionsExt;
        let Some(system) = system().filter(|_| env::which("curl").is_some()) else { return };
        let dir = std::env::temp_dir().join(format!("rastrum-install-release-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = format!("rastrum-cli-9.9.9-{system}");
        let (latest, tagged) = (dir.join("releases/latest/download"), dir.join("releases/download/v9.9.9"));
        for d in [&latest, &tagged, &dir.join(&folder)] {
            std::fs::create_dir_all(d).unwrap();
        }
        let program = dir.join(&folder).join("rastrum");
        std::fs::write(&program, "#!/bin/sh\necho rastrum 9.9.9\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let archive = tagged.join(format!("{folder}.tar.gz"));
        run(Command::new("tar").arg("-czf").arg(&archive).arg("-C").arg(&dir).arg(&folder)).unwrap();
        let sums = |hash: String| std::fs::write(latest.join("SHA256SUMS.txt"), format!("{hash}  {folder}.tar.gz\n")).unwrap();

        let env = Env { repo: dir.clone(), home: dir.clone(), bundle: None };
        let releases = format!("file://{}", dir.join("releases").display());
        let dst = dir.join("bin/rastrum");
        let install = |program| install(&env, &releases, program, &dst, &|_| {});

        sums("0".repeat(64));
        assert!(install(Program::Command).unwrap_err().contains("checksum"));
        assert!(!dst.exists());
        sums(format!("{:x}", Sha256::digest(std::fs::read(&archive).unwrap())));
        install(Program::Command).unwrap();
        assert_eq!(env::version_of(&dst).as_deref(), Some("rastrum 9.9.9"));
        assert!(install(Program::DesktopEditor).unwrap_err().contains("--compile"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

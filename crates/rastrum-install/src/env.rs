//! Where things live on this machine: the repository, the user's
//! configuration and data folders, and the programs on `PATH`.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone)]
pub struct Env {
    /// The Rastrum checkout the installer installs from; when `bundle` is set,
    /// the user's copy of the files in it.
    pub repo: PathBuf,
    pub home: PathBuf,
    /// The files that come with the desktop editor: `bin/rastrum`, the Typst
    /// package, the editor plugins and the documentation, all built.
    pub bundle: Option<PathBuf>,
}

impl Env {
    pub fn new(repo: Option<PathBuf>) -> Result<Env, String> {
        let repo = match repo {
            Some(r) => r,
            // install.sh names it for the installer it downloads. One that is
            // compiled is built from the repository it installs.
            None => match std::env::var_os("RASTRUM_REPO") {
                Some(r) => PathBuf::from(r),
                None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
            },
        };
        let repo = repo
            .canonicalize()
            .map_err(|e| format!("cannot open the repository at {}: {e}", repo.display()))?;
        let repo = strip_verbatim(repo);
        if !repo.join("crates/rastrum-cli/Cargo.toml").is_file() {
            return Err(format!("{} is not a Rastrum checkout", repo.display()));
        }
        let home = dirs::home_dir().ok_or("cannot find your home folder")?;
        Ok(Env { repo, home, bundle: None })
    }

    /// Install from the files that come with the desktop editor. They are
    /// copied to the user's data folder first, since the application may be
    /// moved, updated, or (an AppImage) only there while it runs.
    pub fn bundled(bundle: PathBuf) -> Result<Env, String> {
        let home = dirs::home_dir().ok_or("cannot find your home folder")?;
        let mut env = Env { repo: PathBuf::new(), home, bundle: Some(strip_verbatim(bundle)) };
        env.repo = env.share_dir();
        Ok(env)
    }

    /// Where the installer keeps Rastrum's own files for this user.
    pub fn share_dir(&self) -> PathBuf {
        self.local_data_dir().join("rastrum")
    }

    /// Where the files to install can be read before anything has run.
    pub fn source(&self) -> &Path {
        self.bundle.as_deref().unwrap_or(&self.repo)
    }

    /// The folder `rastrum` goes to unless the user names one: the one with
    /// the user's `rastrum`, so that the new one replaces it. Otherwise
    /// cargo's, if Rust is installed and there is no bundle, or the user's own
    /// folder for programs. Without Rust, cargo's would not be on `PATH`.
    pub fn default_bin(&self) -> PathBuf {
        if self.bundle.is_none() {
            if let Some(root) = std::env::var_os("CARGO_INSTALL_ROOT") {
                return PathBuf::from(root).join("bin");
            }
        }
        if let Some(bin) = self.own_command(&self.commands()) {
            return bin;
        }
        if self.bundle.is_none() {
            let cargo = self.cargo_bin();
            if cargo.is_dir() || which("cargo").is_some() {
                return cargo;
            }
        }
        if cfg!(windows) { self.share_dir().join("bin") } else { self.home.join(".local/bin") }
    }

    fn cargo_bin(&self) -> PathBuf {
        std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| self.home.join(".cargo")).join("bin")
    }

    /// Every `rastrum` on this computer that a terminal or an editor may run,
    /// in the order they are looked up: on `PATH`, then where the VS Code
    /// extension looks when `PATH` has none.
    pub fn commands(&self) -> Vec<PathBuf> {
        let path = search_path().unwrap_or_default();
        commands_in(std::env::split_paths(&path).chain([self.cargo_bin(), self.home.join(".local/bin")]))
    }

    /// The folder of the first of `commands`, if it is the user's to replace:
    /// a file in the home folder, and not a link to a build elsewhere. A later
    /// one would not do, since the first is what runs.
    fn own_command(&self, commands: &[PathBuf]) -> Option<PathBuf> {
        let first = commands.first()?;
        let own = first.starts_with(&self.home) && first.symlink_metadata().is_ok_and(|m| m.is_file());
        own.then(|| first.parent().map(Path::to_path_buf)).flatten()
    }

    /// `$XDG_CONFIG_HOME`, or `~/.config`: where Neovim, Helix and Zed keep
    /// their settings on Linux and macOS.
    pub fn xdg_config(&self) -> PathBuf {
        xdg("XDG_CONFIG_HOME").unwrap_or_else(|| self.home.join(".config"))
    }

    /// `$XDG_DATA_HOME`, or `~/.local/share`.
    pub fn xdg_data(&self) -> PathBuf {
        xdg("XDG_DATA_HOME").unwrap_or_else(|| self.home.join(".local/share"))
    }

    /// `%APPDATA%` on Windows, `~/Library/Application Support` on macOS,
    /// the XDG config folder on Linux.
    pub fn config_dir(&self) -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| self.xdg_config())
    }

    /// `%LOCALAPPDATA%` on Windows.
    pub fn local_data_dir(&self) -> PathBuf {
        dirs::data_local_dir().unwrap_or_else(|| self.xdg_data())
    }

    /// Typst's data folder, whose `typst/packages/local` holds local packages.
    pub fn typst_data_dir(&self) -> PathBuf {
        dirs::data_dir().unwrap_or_else(|| self.xdg_data())
    }

    /// The user's font folder, which the system searches: `~/.local/share/fonts`
    /// on Linux (in a `rastrum` folder), `~/Library/Fonts` on macOS and
    /// `%LOCALAPPDATA%\Microsoft\Windows\Fonts` on Windows.
    pub fn font_dir(&self) -> PathBuf {
        if cfg!(windows) {
            self.local_data_dir().join("Microsoft").join("Windows").join("Fonts")
        } else if cfg!(target_os = "macos") {
            self.home.join("Library/Fonts")
        } else {
            self.xdg_data().join("fonts/rastrum")
        }
    }

    /// The user's folder for the metadata of SMuFL fonts, as the SMuFL
    /// specification gives it for each system.
    pub fn smufl_dir(&self) -> PathBuf {
        self.local_data_dir().join("SMuFL").join("Fonts")
    }

    /// A path for display, with the home folder shortened to `~`.
    pub fn show(&self, p: &Path) -> String {
        match p.strip_prefix(&self.home) {
            Ok(rest) if !cfg!(windows) => format!("~/{}", rest.display()),
            _ => p.display().to_string(),
        }
    }
}

/// The `rastrum` programs in `dirs`, each file once.
fn commands_in(dirs: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let name = format!("rastrum{}", std::env::consts::EXE_SUFFIX);
    let mut seen = Vec::new();
    dirs.filter(|d| d.is_absolute())
        .map(|d| d.join(&name))
        .filter(|p| is_executable(p))
        .filter(|p| {
            let real = p.canonicalize().unwrap_or_else(|_| p.clone());
            let new = !seen.contains(&real);
            seen.push(real);
            new
        })
        .collect()
}

fn xdg(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// `\\?\C:\…` paths confuse editors and Emacs Lisp; use `C:\…`.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// `PATH`, as the user's terminal has it. A program started from the macOS
/// Dock or a Linux menu may get a shorter one, without Homebrew or cargo.
pub fn search_path() -> Option<std::ffi::OsString> {
    static PATH: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let own = std::env::var_os("PATH");
        if cfg!(windows) || std::io::IsTerminal::is_terminal(&std::io::stdin()) {
            return own;
        }
        let shell = std::env::var_os("SHELL")?;
        let out = Command::new(shell).args(["-lc", "printf '\\n%s' \"$PATH\""]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok();
        let theirs = out.filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok()).and_then(|t| t.lines().last().map(str::to_string)).unwrap_or_default();
        let mut dirs: Vec<PathBuf> = std::env::split_paths(&theirs).filter(|p| p.is_absolute()).collect();
        for p in own.iter().flat_map(std::env::split_paths) {
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }
        std::env::join_paths(dirs).ok().or(own)
    })
    .clone()
}

/// The full path of a program on `PATH` (with `PATHEXT` on Windows, so that
/// `code` finds `code.cmd`).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = search_path()?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .map(|e| e.to_ascii_lowercase())
            .chain([String::new()])
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path) {
        for ext in &exts {
            let candidate = dir.join(format!("{name}{ext}"));
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

/// The first line a program prints for `--version`, if it runs.
pub fn version_of(program: &Path) -> Option<String> {
    let out = Command::new(program).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

/// Whether `dir` is one of the folders on `PATH`.
pub fn on_path(dir: &Path) -> bool {
    let Some(path) = search_path() else { return false };
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    std::env::split_paths(&path).any(|p| p.canonicalize().unwrap_or(p) == dir)
}

/// A path as Emacs Lisp and Lua strings want it: forward slashes, with
/// backslashes and quotes escaped.
pub fn quoted(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/").replace('"', "\\\"");
    format!("\"{s}\"")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn replaces_the_rastrum_that_runs() {
        let home = std::env::temp_dir().join(format!("rastrum-commands-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let dir = |name: &str| home.join(name);
        for name in ["cargo", "local"] {
            std::fs::create_dir_all(dir(name)).unwrap();
            let program = dir(name).join("rastrum");
            std::fs::write(&program, "").unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::create_dir_all(dir("link")).unwrap();
        symlink(dir("cargo").join("rastrum"), dir("link/rastrum")).unwrap();
        let env = Env { repo: PathBuf::new(), home: home.clone(), bundle: None };
        let find = |names: &[&str]| commands_in(names.iter().map(|n| dir(n)));

        let both = find(&["none", "cargo", "local", "cargo"]);
        assert_eq!(both, [dir("cargo/rastrum"), dir("local/rastrum")]);
        assert_eq!(env.own_command(&both), Some(dir("cargo")));
        // A link may lead to a checkout's build, which is not ours to replace.
        let linked = find(&["link", "cargo", "local"]);
        assert_eq!(linked, [dir("link/rastrum"), dir("local/rastrum")]);
        assert_eq!(env.own_command(&linked), None);
        // Nor is one outside the home folder.
        assert_eq!(Env { home: dir("elsewhere"), ..env.clone() }.own_command(&both), None);
        assert_eq!(env.own_command(&[]), None);
        std::fs::remove_dir_all(&home).unwrap();
    }
}

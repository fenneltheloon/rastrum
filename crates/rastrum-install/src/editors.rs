//! Finding the user's editors and the steps that set each one up with the
//! files in the repository's `editors/` folder.

use std::path::PathBuf;

use crate::env::{self, quoted, Env};
use crate::plan::{run, Action, Plan};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorId {
    VsCode,
    Neovim,
    Vim,
    Emacs,
    Zed,
    JetBrains,
    Helix,
    NotepadPlusPlus,
}

pub const ALL: [EditorId; 8] = [
    EditorId::VsCode,
    EditorId::Neovim,
    EditorId::Vim,
    EditorId::Emacs,
    EditorId::Zed,
    EditorId::JetBrains,
    EditorId::Helix,
    EditorId::NotepadPlusPlus,
];

impl EditorId {
    pub fn name(self) -> &'static str {
        match self {
            EditorId::VsCode => "VS Code (and VSCodium, Cursor)",
            EditorId::Neovim => "Neovim",
            EditorId::Vim => "Vim",
            EditorId::Emacs => "Emacs",
            EditorId::Zed => "Zed",
            EditorId::JetBrains => "JetBrains IDEs",
            EditorId::Helix => "Helix",
            EditorId::NotepadPlusPlus => "Notepad++",
        }
    }

    /// The name on the command line: `--editors vscode,nvim`.
    pub fn key(self) -> &'static str {
        match self {
            EditorId::VsCode => "vscode",
            EditorId::Neovim => "nvim",
            EditorId::Vim => "vim",
            EditorId::Emacs => "emacs",
            EditorId::Zed => "zed",
            EditorId::JetBrains => "jetbrains",
            EditorId::Helix => "helix",
            EditorId::NotepadPlusPlus => "notepad++",
        }
    }

    pub fn from_key(s: &str) -> Option<EditorId> {
        let s = s.trim().to_ascii_lowercase();
        let alias = match s.as_str() {
            "code" | "vs-code" => "vscode",
            "neovim" => "nvim",
            "hx" => "helix",
            "idea" | "intellij" => "jetbrains",
            "npp" | "notepadpp" => "notepad++",
            other => other,
        };
        ALL.into_iter().find(|e| e.key() == alias)
    }

    /// What setting it up does, in a sentence.
    pub fn summary(self) -> &'static str {
        match self {
            EditorId::VsCode => "Builds the extension and installs it into each VS Code found.",
            EditorId::Neovim => "Installs the plugin as a Neovim package and turns it on (plugin/rastrum-setup.lua).",
            EditorId::Vim => "Installs highlighting and the file type as a Vim package.",
            EditorId::Emacs => "Adds rastrum-mode with Eglot to your init file, in a marked section.",
            EditorId::Zed => "Adds preview and export tasks. You install the extension from Zed.",
            EditorId::JetBrains => "Adds Rastrum external tools to each IDE. You add LSP4IJ and the TextMate bundle.",
            EditorId::Helix => "Adds the language and server to languages.toml and builds the grammar.",
            EditorId::NotepadPlusPlus => "Installs the user-defined language for highlighting and folding.",
        }
    }
}

/// An editor and where it was found, if it was.
#[derive(Clone, Debug)]
pub struct Found {
    pub id: EditorId,
    pub found: Option<String>,
}

pub fn detect(env: &Env) -> Vec<Found> {
    ALL.into_iter().map(|id| Found { id, found: find(id, env) }).collect()
}

fn find(id: EditorId, env: &Env) -> Option<String> {
    let show_bin = |names: &[&str]| -> Option<String> {
        let found: Vec<String> = names.iter().filter(|n| env::which(n).is_some()).map(|n| n.to_string()).collect();
        (!found.is_empty()).then(|| found.join(", "))
    };
    match id {
        EditorId::VsCode => show_bin(&vscode_commands()).or_else(|| vscode_dir(env).is_dir().then(|| "~/.vscode".into())),
        EditorId::Neovim => show_bin(&["nvim"]),
        EditorId::Vim => show_bin(&["vim", "gvim", "mvim"]),
        EditorId::Emacs => show_bin(&["emacs"]).or_else(|| emacs_init(env).filter(|p| p.exists()).map(|p| env.show(&p))),
        EditorId::Zed => show_bin(&["zed", "zeditor", "zedit"]).or_else(|| zed_dir(env).is_dir().then(|| env.show(&zed_dir(env)))),
        EditorId::JetBrains => {
            let ides = jetbrains_configs(env);
            (!ides.is_empty()).then(|| {
                ides.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>().join(", ")
            })
        }
        EditorId::Helix => show_bin(&["hx", "helix"]),
        EditorId::NotepadPlusPlus => {
            let dir = env.config_dir().join("Notepad++");
            (cfg!(windows) && dir.is_dir()).then(|| dir.display().to_string())
        }
    }
}

fn vscode_commands() -> Vec<&'static str> {
    vec!["code", "codium", "cursor", "code-insiders"]
}

fn vscode_dir(env: &Env) -> PathBuf {
    env.home.join(".vscode/extensions")
}

/// Neovim's data folder (packages) and configuration folder.
fn nvim_dirs(env: &Env) -> (PathBuf, PathBuf) {
    if cfg!(windows) {
        (env.local_data_dir().join("nvim-data"), env.local_data_dir().join("nvim"))
    } else {
        (env.xdg_data().join("nvim"), env.xdg_config().join("nvim"))
    }
}

fn vim_dir(env: &Env) -> PathBuf {
    env.home.join(if cfg!(windows) { "vimfiles" } else { ".vim" })
}

/// The init file Emacs reads: the first that exists, else `~/.emacs.d/init.el`.
fn emacs_init(env: &Env) -> Option<PathBuf> {
    let home = if cfg!(windows) {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| env.config_dir())
    } else {
        env.home.clone()
    };
    let candidates = [home.join(".emacs.d/init.el"), env.xdg_config().join("emacs/init.el"), home.join(".emacs"), home.join(".emacs.el")];
    Some(candidates.iter().find(|p| p.is_file()).cloned().unwrap_or_else(|| candidates[0].clone()))
}

fn zed_dir(env: &Env) -> PathBuf {
    if cfg!(windows) {
        env.config_dir().join("Zed")
    } else {
        env.xdg_config().join("zed")
    }
}

fn helix_dir(env: &Env) -> PathBuf {
    if cfg!(windows) {
        env.config_dir().join("helix")
    } else {
        env.xdg_config().join("helix")
    }
}

/// Each JetBrains IDE's configuration folder, such as `IntelliJIdea2025.2`.
fn jetbrains_configs(env: &Env) -> Vec<PathBuf> {
    let root = env.config_dir().join("JetBrains");
    let Ok(entries) = std::fs::read_dir(&root) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            // Product folders end in a version: `PyCharm2025.1`.
            let name = p.file_name().unwrap().to_string_lossy();
            name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && name.contains("20")
                && name.chars().last().is_some_and(|c| c.is_ascii_digit())
        })
        .collect();
    dirs.sort();
    dirs
}

/// The steps that set up one editor.
pub fn plan(id: EditorId, env: &Env, plan: &mut Plan) {
    let repo = &env.repo;
    let editors = repo.join("editors");
    match id {
        EditorId::VsCode => {
            let ext = editors.join("vscode");
            let vsix = repo.join("target/rastrum-vscode.vsix");
            let vsix_s = vsix.to_string_lossy().to_string();
            let commands: Vec<&str> = vscode_commands().into_iter().filter(|c| env::which(c).is_some()).collect();
            if env.source().join("editors/rastrum.vsix").is_file() {
                // Packaged already, with the desktop editor.
                let vsix = editors.join("rastrum.vsix").to_string_lossy().to_string();
                for c in &commands {
                    plan.step("vscode", format!("VS Code: install into `{c}`"), run(c, &["--install-extension", &vsix, "--force"], &env.home));
                }
                if commands.is_empty() {
                    plan.note_lines("VS Code", vec!["No `code` command was found. In VS Code, run “Extensions: Install from VSIX…” and pick".into(), format!("{}.", env.show(&editors.join("rastrum.vsix")))]);
                } else {
                    plan.note("VS Code", &["Reload open windows (Developer: Reload Window) to load the extension."]);
                }
                return;
            }
            plan.step("vscode", "VS Code: install the extension's dependencies", run("npm", &["install", "--no-audit", "--no-fund"], &ext));
            plan.step("vscode", "VS Code: compile the extension", run("npm", &["run", "compile"], &ext));
            if commands.is_empty() {
                // No `code` command: link the folder into ~/.vscode/extensions.
                plan.step(
                    "vscode",
                    "VS Code: link the extension",
                    Action::Link { src: ext.clone(), dst: vscode_dir(env).join("rastrum.rastrum-0.2.0") },
                );
                plan.note("VS Code", &["Reload the window (Developer: Reload Window) to load the extension."]);
            } else {
                plan.step(
                    "vscode",
                    "VS Code: package the extension",
                    run("npx", &["--yes", "@vscode/vsce@3", "package", "--skip-license", "--out", &vsix_s], &ext),
                );
                for c in commands {
                    plan.step("vscode", format!("VS Code: install into `{c}`"), run(c, &["--install-extension", &vsix_s, "--force"], repo));
                }
                plan.note("VS Code", &["Reload open windows (Developer: Reload Window) to load the extension."]);
            }
        }
        EditorId::Neovim => {
            let (data, config) = nvim_dirs(env);
            plan.step(
                "nvim",
                "Neovim: install the plugin as a package",
                Action::Link { src: editors.join("nvim"), dst: data.join("site/pack/rastrum/start/rastrum") },
            );
            plan.step(
                "nvim",
                "Neovim: turn the plugin on",
                Action::Write { path: config.join("plugin/rastrum-setup.lua"), contents: NVIM_SETUP.into(), keep: true },
            );
            plan.note(
                "Neovim",
                &[
                    "With nvim-treesitter, run :TSInstall rastrum for tree-sitter highlighting.",
                    "Settings go in plugin/rastrum-setup.lua. If you load Rastrum with a plugin",
                    "manager instead, delete that file.",
                ],
            );
        }
        EditorId::Vim => {
            let pack = vim_dir(env).join("pack/rastrum/start/rastrum");
            for sub in ["syntax", "ftplugin"] {
                plan.step("vim", format!("Vim: install {sub}/"), Action::Link { src: editors.join("nvim").join(sub), dst: pack.join(sub) });
            }
            plan.step(
                "vim",
                "Vim: detect .ras files",
                Action::Write { path: pack.join("ftdetect/rastrum.vim"), contents: VIM_FTDETECT.into(), keep: false },
            );
            plan.note(
                "Vim",
                &[
                    "For the language server, register `rastrum lsp` with vim-lsp, coc.nvim or",
                    "ALE (the Editors chapter has the vim-lsp snippet).",
                ],
            );
        }
        EditorId::Emacs => {
            let init = emacs_init(env).expect("an init file");
            let body = format!(
                "(add-to-list 'load-path {})\n(require 'rastrum-mode)\n(add-hook 'rastrum-mode-hook #'eglot-ensure)",
                quoted(&editors.join("emacs"))
            );
            plan.step("emacs", "Emacs: load rastrum-mode with Eglot", Action::Block { path: init, comment: ";;", body, unless: Some("rastrum-mode") });
            plan.note(
                "Emacs",
                &["For tree-sitter highlighting, run M-x rastrum-install-grammar once and use rastrum-ts-mode."],
            );
        }
        EditorId::Zed => {
            plan.step(
                "zed",
                "Zed: add preview and export tasks",
                Action::Copy { src: editors.join("zed/tasks.json"), dst: zed_dir(env).join("tasks.json"), keep: true },
            );
            plan.note_lines(
                "Zed",
                vec![
                    "Zed installs extensions only from its own window: Extensions → Install Dev".into(),
                    format!("Extension, and pick {}.", env.show(&editors.join("zed"))),
                    "If you already had a tasks.json, merge in editors/zed/tasks.json yourself.".into(),
                ],
            );
        }
        EditorId::JetBrains => {
            let ides = jetbrains_configs(env);
            if ides.is_empty() {
                plan.note(
                    "JetBrains IDEs",
                    &["No JetBrains IDE settings were found. Start the IDE once, then run the installer again."],
                );
                return;
            }
            for ide in ides {
                let name = ide.file_name().unwrap().to_string_lossy().to_string();
                plan.step(
                    "jetbrains",
                    format!("{name}: add Rastrum external tools"),
                    Action::Write { path: ide.join("tools/Rastrum.xml"), contents: JETBRAINS_TOOLS.into(), keep: false },
                );
            }
            plan.note_lines(
                "JetBrains IDEs",
                vec![
                    "Restart the IDE, then:".into(),
                    "• Highlighting: Settings → Editor → TextMate Bundles → +, and pick".into(),
                    format!("  {}.", env.show(&editors.join("vscode"))),
                    "• Language server: install the LSP4IJ plugin, then Languages & Frameworks →".into(),
                    "  Language Servers → +, Import from custom template…, and pick".into(),
                    format!("  {}.", env.show(&editors.join("jetbrains/lsp4ij-template"))),
                    "• Tools → External Tools → Rastrum has Preview, Export and Profile.".into(),
                ],
            );
        }
        EditorId::Helix => {
            let dir = helix_dir(env);
            let languages = std::fs::read_to_string(env.source().join("editors/helix/languages.toml")).unwrap_or_default();
            let body = languages.lines().skip_while(|l| l.starts_with('#') || l.trim().is_empty()).collect::<Vec<_>>().join("\n");
            plan.step(
                "helix",
                "Helix: add Rastrum to languages.toml",
                Action::Block { path: dir.join("languages.toml"), comment: "#", body, unless: Some("name = \"rastrum\"") },
            );
            plan.step(
                "helix",
                "Helix: install the highlighting queries",
                Action::Link { src: editors.join("tree-sitter-rastrum/queries"), dst: dir.join("runtime/queries/rastrum") },
            );
            let hx = if env::which("hx").is_some() { "hx" } else { "helix" };
            plan.step("helix", "Helix: fetch the grammar", run(hx, &["--grammar", "fetch"], repo));
            plan.step("helix", "Helix: build the grammar", run(hx, &["--grammar", "build"], repo));
        }
        EditorId::NotepadPlusPlus => {
            if !cfg!(windows) {
                plan.note("Notepad++", &["Notepad++ runs on Windows: run the installer there to set it up."]);
                return;
            }
            let dir = env.config_dir().join("Notepad++");
            plan.step(
                "notepad++",
                "Notepad++: install the Rastrum language",
                Action::Copy { src: editors.join("notepad++/rastrum.udl.xml"), dst: dir.join("userDefineLangs/rastrum.xml"), keep: false },
            );
            plan.note(
                "Notepad++",
                &[
                    "Restart Notepad++. For the language server, install the NppLspClient plugin",
                    "and add the [lspservers.\"rastrum\"] section from editors/notepad++/README.md.",
                ],
            );
        }
    }
}

const NVIM_SETUP: &str = r#"-- Added by the Rastrum installer: turns on the Rastrum plugin (language
-- server, preview and export commands). Change the settings here, or delete
-- this file if you set Rastrum up with a plugin manager.
local ok, rastrum = pcall(require, "rastrum")
if ok then
  rastrum.setup({
    settings = { inlayHints = { barNumbers = "every", pitches = false, durations = false } },
    follow_cursor = true,
  })
end
"#;

const VIM_FTDETECT: &str = "\" Added by the Rastrum installer.\nautocmd BufRead,BufNewFile *.ras setfiletype rastrum\n";

const JETBRAINS_TOOLS: &str = r#"<toolSet name="Rastrum">
  <tool name="Preview" description="Open the Rastrum live preview in the browser" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="false" showConsoleOnStdErr="false" synchronizeAfterRun="false">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="preview &quot;$FilePath$&quot; --open --jump &quot;idea --line {line} {file}&quot;" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
  <tool name="Export PDF" description="Compile the score to PDF" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="false" showConsoleOnStdErr="true" synchronizeAfterRun="true">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="compile &quot;$FilePath$&quot;" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
  <tool name="Export MusicXML" description="Export the score for other notation programs" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="false" showConsoleOnStdErr="true" synchronizeAfterRun="true">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="compile &quot;$FilePath$&quot; -f musicxml" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
  <tool name="Export Compressed MusicXML" description="Export the score for other notation programs, compressed (.mxl)" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="false" showConsoleOnStdErr="true" synchronizeAfterRun="true">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="compile &quot;$FilePath$&quot; -f mxl" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
  <tool name="Export MIDI" description="Export the score as a MIDI file, as it sounds" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="false" showConsoleOnStdErr="true" synchronizeAfterRun="true">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="compile &quot;$FilePath$&quot; -f mid" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
  <tool name="Import MusicXML or MIDI" description="Read the file into a new score beside it" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="true" showConsoleOnStdErr="true" synchronizeAfterRun="true">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="import &quot;$FilePath$&quot;" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
  <tool name="Full Score and Parts" description="Build the full score and every part score" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="false" showConsoleOnStdErr="true" synchronizeAfterRun="true">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="build &quot;$FilePath$&quot;" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
  <tool name="Profile" description="Time each phase of a compilation" showInMainMenu="true" showInEditor="true" showInProject="true" showInSearchPopup="true" disabled="false" useConsole="true" showConsoleOnStdOut="true" showConsoleOnStdErr="true" synchronizeAfterRun="false">
    <exec>
      <option name="COMMAND" value="rastrum" />
      <option name="PARAMETERS" value="profile &quot;$FilePath$&quot;" />
      <option name="WORKING_DIRECTORY" value="$FileDir$" />
    </exec>
  </tool>
</toolSet>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        for id in ALL {
            assert_eq!(EditorId::from_key(id.key()), Some(id));
        }
        assert_eq!(EditorId::from_key("Neovim"), Some(EditorId::Neovim));
        assert_eq!(EditorId::from_key("hx"), Some(EditorId::Helix));
        assert_eq!(EditorId::from_key("sublime"), None);
    }

    /// MusicXML and MIDI are offered next to PDF wherever the installer sets up exports.
    #[test]
    fn musicxml_and_midi_are_among_the_exports() {
        let zed = include_str!("../../../editors/zed/tasks.json");
        for name in ["Export MusicXML", "Export Compressed MusicXML", "Export MIDI"] {
            assert!(JETBRAINS_TOOLS.contains(&format!("<tool name=\"{name}\"")), "{name}");
            assert!(zed.contains(&name.replacen("Export", "export", 1).replace("Compressed", "compressed")), "{name}");
        }
        assert!(JETBRAINS_TOOLS.contains("compile &quot;$FilePath$&quot; -f musicxml"));
        assert!(JETBRAINS_TOOLS.contains("compile &quot;$FilePath$&quot; -f mid"));
        assert!(JETBRAINS_TOOLS.contains("import &quot;$FilePath$&quot;") && zed.contains(r#"["import", "$ZED_FILE"]"#));
        assert_eq!(JETBRAINS_TOOLS.matches("<tool ").count(), JETBRAINS_TOOLS.matches("</tool>").count());
    }
}

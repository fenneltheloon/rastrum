//! What the editor remembers between runs, in
//! `<config folder>/rastrum/editor.json`.

use std::path::PathBuf;

use rastrum_ide::HintConfig;
use serde::{Deserialize, Serialize};

use crate::theme::{Accent, Choice};

pub const CODE_FONT: &str = "Noto Sans Mono";

/// When changed files are saved without being asked to, as in VS Code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoSave {
    /// Once nothing was typed for `auto_save_delay`.
    AfterDelay,
    /// When the code, or the window, loses the focus.
    OnFocusChange,
    /// When the window does.
    OnWindowChange,
    #[default]
    #[serde(other)]
    Off,
}

impl AutoSave {
    pub const ALL: [AutoSave; 4] = [AutoSave::Off, AutoSave::AfterDelay, AutoSave::OnFocusChange, AutoSave::OnWindowChange];
}

impl std::fmt::Display for AutoSave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            AutoSave::Off => "Off",
            AutoSave::AfterDelay => "After a delay",
            AutoSave::OnFocusChange => "When you leave the code",
            AutoSave::OnWindowChange => "When you leave the window",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: Choice,
    pub accent: Accent,
    /// The code's font family.
    pub code_font: String,
    pub code_size: f32,
    /// Named as in the settings of the other editors.
    pub inlay_hints: HintConfig,
    pub explorer: bool,
    pub problems: bool,
    /// Whether the code is shown, and how many previews.
    pub code: bool,
    pub previews: usize,
    /// Previews one above the other, not side by side.
    pub stacked: bool,
    /// The share of the explorer, of the code beside the previews, and of
    /// each preview in what is left.
    pub ratios: Vec<f32>,
    pub follow_cursor: bool,
    pub sync_scroll: bool,
    /// Dark pages in the previews while the theme is dark.
    pub dark_pages: bool,
    pub auto_save: AutoSave,
    /// Milliseconds.
    pub auto_save_delay: u64,
    /// The last session.
    pub folder: Option<PathBuf>,
    pub open: Vec<PathBuf>,
    pub active: usize,
    pub recent: Vec<PathBuf>,
    /// Where the last new score was put.
    pub projects: Option<PathBuf>,
    pub window: (f32, f32),
    /// The setup window was shown.
    pub set_up: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Choice::Auto,
            accent: Accent::default(),
            code_font: CODE_FONT.into(),
            code_size: 14.0,
            inlay_hints: HintConfig::default(),
            explorer: true,
            problems: false,
            code: true,
            previews: 1,
            stacked: false,
            ratios: vec![],
            follow_cursor: true,
            sync_scroll: false,
            dark_pages: false,
            auto_save: AutoSave::Off,
            auto_save_delay: 1000,
            folder: None,
            open: vec![],
            active: 0,
            recent: vec![],
            projects: None,
            window: (1360.0, 860.0),
            set_up: false,
        }
    }
}

/// The folder of what the editor keeps.
pub fn folder() -> Option<PathBuf> {
    std::env::var_os("RASTRUM_EDITOR_CONFIG").map(PathBuf::from).or_else(|| Some(dirs::config_dir()?.join("rastrum")))
}

fn file() -> Option<PathBuf> {
    Some(folder()?.join("editor.json"))
}

impl Settings {
    /// The settings kept, or the defaults.
    pub fn load() -> Settings {
        file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(f) = file() else { return };
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(f.parent().expect("a folder"))?;
            let tmp = f.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
            std::fs::rename(&tmp, &f)
        };
        if let Err(e) = write() {
            eprintln!("cannot write {}: {e}", f.display());
        }
    }

    pub fn remember(&mut self, folder: &std::path::Path) {
        self.recent.retain(|r| r != folder);
        self.recent.insert(0, folder.to_path_buf());
        self.recent.truncate(8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_settings_still_load() {
        let s: Settings = serde_json::from_str(r#"{ "theme": "dark", "codeSize": 16, "gone": 1 }"#).unwrap();
        assert_eq!((s.theme, s.code_size, s.code_font.as_str(), s.previews), (Choice::Dark, 16.0, CODE_FONT, 1));
        assert_eq!(s.accent, Accent::default());
        assert_eq!(s.inlay_hints.bar_numbers, "every");
    }

    #[test]
    fn auto_save_is_written_as_in_vs_code() {
        for (name, mode) in [("off", AutoSave::Off), ("afterDelay", AutoSave::AfterDelay), ("onFocusChange", AutoSave::OnFocusChange), ("onWindowChange", AutoSave::OnWindowChange)] {
            let s: Settings = serde_json::from_str(&format!(r#"{{ "autoSave": "{name}", "autoSaveDelay": 500 }}"#)).unwrap();
            assert_eq!((s.auto_save, s.auto_save_delay), (mode, 500));
            assert_eq!(serde_json::to_value(mode).unwrap(), name);
        }
        let s: Settings = serde_json::from_str(r#"{ "theme": "dark", "autoSave": "sometimes" }"#).unwrap();
        assert_eq!((s.theme, s.auto_save), (Choice::Dark, AutoSave::Off));
    }

    #[test]
    fn a_wrong_accent_keeps_the_other_settings() {
        for (json, accent) in [(r##"{ "theme": "dark", "accent": "#b0352b" }"##, Accent([0xb0, 0x35, 0x2b])), (r#"{ "theme": "dark", "accent": "mauve" }"#, Accent::default())] {
            let s: Settings = serde_json::from_str(json).unwrap();
            assert_eq!((s.theme, s.accent), (Choice::Dark, accent));
        }
    }
}

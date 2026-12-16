//! The Zed extension for Rastrum: runs `rastrum lsp` from the `PATH` (or the
//! `binary.path` in the `lsp.rastrum` settings) and passes the `rastrum`
//! settings to it.

use zed_extension_api::{self as zed, settings::LspSettings, LanguageServerId, Result};

struct Rastrum;

impl zed::Extension for Rastrum {
    fn new() -> Self {
        Rastrum
    }

    fn language_server_command(&mut self, _id: &LanguageServerId, worktree: &zed::Worktree) -> Result<zed::Command> {
        let settings = LspSettings::for_worktree("rastrum", worktree).ok();
        let binary = settings.as_ref().and_then(|s| s.binary.as_ref());
        let command = match binary.and_then(|b| b.path.clone()) {
            Some(p) => p,
            None => worktree.which("rastrum").ok_or("rastrum is not on the PATH: install it (cargo install --path crates/rastrum-cli) or set lsp.rastrum.binary.path")?,
        };
        let args = binary.and_then(|b| b.arguments.clone()).unwrap_or_else(|| vec!["lsp".into()]);
        Ok(zed::Command { command, args, env: worktree.shell_env() })
    }

    fn language_server_initialization_options(&mut self, _id: &LanguageServerId, worktree: &zed::Worktree) -> Result<Option<zed::serde_json::Value>> {
        let s = LspSettings::for_worktree("rastrum", worktree).ok();
        Ok(s.and_then(|s| s.initialization_options))
    }

    fn language_server_workspace_configuration(&mut self, _id: &LanguageServerId, worktree: &zed::Worktree) -> Result<Option<zed::serde_json::Value>> {
        let s = LspSettings::for_worktree("rastrum", worktree).ok();
        Ok(s.and_then(|s| s.settings).map(|v| zed::serde_json::json!({ "rastrum": v })))
    }
}

zed::register_extension!(Rastrum);

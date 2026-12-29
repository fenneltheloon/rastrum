//! The files that come with an installed editor: the `rastrum` command, the
//! Typst package, the plugins for other editors and the documentation.

use std::path::PathBuf;

/// Their folder, or `None` for an editor built from a checkout.
pub fn dir() -> Option<PathBuf> {
    const NAME: &str = "rastrum-files";
    let set = std::env::var_os("RASTRUM_EDITOR_FILES").map(PathBuf::from);
    let exe = std::env::current_exe().ok().and_then(|e| std::fs::canonicalize(e).ok());
    let beside = exe.as_ref().and_then(|e| e.parent()).map(|dir| {
        [
            // Windows.
            dir.join(NAME),
            // macOS: Contents/MacOS/rastrum-editor.
            dir.join("../Resources").join(NAME),
            // Linux: usr/bin/rastrum-editor.
            dir.join("../lib/rastrum-editor").join(NAME),
        ]
    });
    set.into_iter().chain(beside.into_iter().flatten()).find(|d| d.is_dir())
}

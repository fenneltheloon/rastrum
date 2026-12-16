//! Unsaved editor buffers. The language server records the text of every
//! open file here, and the compiler reads a file from here before the disk,
//! so diagnostics and the preview follow typing, not saving.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

static FILES: RwLock<Option<HashMap<PathBuf, String>>> = RwLock::new(None);

fn key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Set (or with `None`, forget) the text of an open file.
pub fn set(path: &Path, text: Option<String>) {
    let mut files = FILES.write().unwrap();
    let map = files.get_or_insert_with(HashMap::new);
    match text {
        Some(t) => {
            map.insert(key(path), t);
        }
        None => {
            map.remove(&key(path));
        }
    }
}

/// The text of a file: the editor's buffer if it is open, else the disk.
pub fn read(path: &Path) -> std::io::Result<String> {
    if let Some(t) = FILES.read().unwrap().as_ref().and_then(|m| m.get(&key(path))) {
        return Ok(t.clone());
    }
    std::fs::read_to_string(path)
}

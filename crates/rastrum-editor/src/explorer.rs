//! The file explorer: the open folder as a tree of rows.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub folder: bool,
    pub open: bool,
}

#[derive(Default)]
pub struct Explorer {
    pub root: Option<PathBuf>,
    open: BTreeSet<PathBuf>,
    pub rows: Vec<Row>,
}

impl Explorer {
    pub fn set_root(&mut self, root: Option<PathBuf>) {
        self.root = root;
        self.open.clear();
        self.refresh();
    }

    pub fn toggle(&mut self, folder: &Path) {
        if !self.open.remove(folder) {
            self.open.insert(folder.to_path_buf());
        }
        self.refresh();
    }

    /// Open the folders above a file, so that its row shows.
    pub fn reveal(&mut self, file: &Path) {
        let Some(root) = &self.root else { return };
        let above: Vec<PathBuf> = file.ancestors().skip(1).take_while(|p| *p != root).map(Path::to_path_buf).collect();
        if file.starts_with(root) && above.iter().any(|p| !self.open.contains(p)) {
            self.open.extend(above);
            self.refresh();
        }
    }

    /// Read the folders shown again.
    pub fn refresh(&mut self) {
        self.rows.clear();
        if let Some(root) = self.root.clone() {
            let mut rows = vec![];
            self.read(&root, 0, &mut rows);
            self.rows = rows;
        }
    }

    fn read(&self, dir: &Path, depth: usize, out: &mut Vec<Row>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut rows: Vec<Row> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let path = e.path();
                let folder = path.is_dir();
                (!name.starts_with('.')).then(|| Row { open: folder && self.open.contains(&path), path, name, depth, folder })
            })
            .take(5000)
            .collect();
        rows.sort_by_cached_key(|r| (!r.folder, natural(&r.name)));
        for r in rows {
            let inside = (r.open && depth < 40).then(|| r.path.clone());
            out.push(r);
            if let Some(d) = inside {
                self.read(&d, depth + 1, out);
            }
        }
    }

    /// The folders whose files show.
    pub fn folders(&self) -> BTreeSet<PathBuf> {
        self.root.iter().cloned().chain(self.rows.iter().filter(|r| r.open).map(|r| r.path.clone())).collect()
    }
}

/// A key that sorts `2.ras` before `10.ras`.
fn natural(name: &str) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = vec![];
    let mut rest = name;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        let after = rest[digits..].find(|c: char| !c.is_ascii_digit()).map_or(rest.len(), |i| digits + i);
        out.push((rest[..digits].to_lowercase(), rest[digits..after].parse().unwrap_or(0)));
        rest = &rest[after..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_folders_first_and_numbers_in_order() {
        let dir = std::env::temp_dir().join(format!("rastrum-explorer-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("parts/horn")).unwrap();
        for f in ["10.ras", "2.ras", "Score.ras", ".hidden", "parts/a.ras", "parts/horn/1.ras"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        let mut e = Explorer::default();
        e.set_root(Some(dir.clone()));
        let names = |e: &Explorer| e.rows.iter().map(|r| format!("{}{}", " ".repeat(r.depth), r.name)).collect::<Vec<_>>();
        assert_eq!(names(&e), ["parts", "2.ras", "10.ras", "Score.ras"]);
        e.reveal(&dir.join("parts/horn/1.ras"));
        assert_eq!(names(&e), ["parts", " horn", "  1.ras", " a.ras", "2.ras", "10.ras", "Score.ras"]);
        assert_eq!(e.folders().len(), 3);
        e.toggle(&dir.join("parts"));
        assert_eq!(e.rows.len(), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

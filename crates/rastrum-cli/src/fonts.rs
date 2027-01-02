//! Fonts: where rastrum looks for them, and finding the music font a score
//! asks for.
//!
//! Text fonts come from, in order: the font paths (`--font-path`, `[fonts]
//! paths` in rastrum.toml, `RASTRUM_FONT_PATHS`), the fonts embedded in the
//! binary (the Noto fonts, and Typst's for code and equations), and the system's fonts
//! (unless `--ignore-system-fonts`). Typst picks among them by family name
//! (`#set text(font: "EB Garamond")`).
//!
//! The music font (`#set music(font: …)`) is a SMuFL font, drawn by the
//! engraver rather than by Typst: it is found by path or by family name in the
//! same places, with its metadata beside it or in the standard SMuFL folders.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use rastrum_core::{MusicFont, MusicFontRequest};
#[cfg(feature = "embed-typst")]
use typst::text::FontInfo;
#[cfg(feature = "embed-typst")]
use typst_kit::fonts::FontPath;

/// Where fonts come from: the command line and rastrum.toml.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FontConfig {
    /// Folders (searched recursively) and font files.
    pub paths: Vec<PathBuf>,
    /// Leave out the system's fonts.
    pub ignore_system: bool,
}

/// The process's configuration, from its command line.
static CONFIG: OnceLock<Arc<FontConfig>> = OnceLock::new();

thread_local! {
    /// The configuration of the project this thread is compiling, in the
    /// language server.
    static PROJECT: RefCell<Option<Arc<FontConfig>>> = const { RefCell::new(None) };
}

/// Set the font configuration. Call before the first compilation; later
/// calls are ignored.
pub fn configure(cfg: FontConfig) {
    let _ = CONFIG.set(Arc::new(cfg));
}

/// Compile with a project's fonts on this thread from now on: `cfg`'s paths,
/// then the process's own. The language server serves projects with different
/// `[fonts]` settings, which can also change while it runs.
pub fn configure_project(mut cfg: FontConfig) {
    let base = process_config();
    cfg.paths.extend(base.paths.iter().cloned());
    cfg.ignore_system |= base.ignore_system;
    PROJECT.with(|p| *p.borrow_mut() = Some(Arc::new(cfg)));
}

fn process_config() -> Arc<FontConfig> {
    CONFIG.get_or_init(Default::default).clone()
}

/// The configuration to compile with on this thread.
pub fn config() -> Arc<FontConfig> {
    PROJECT.with(|p| p.borrow().clone()).unwrap_or_else(process_config)
}

/// A value computed once for each font configuration, and kept: a process
/// sees few of them.
pub struct PerConfig<T: 'static>(Mutex<Option<HashMap<Arc<FontConfig>, &'static T>>>);

impl<T> PerConfig<T> {
    pub const fn new() -> Self {
        PerConfig(Mutex::new(None))
    }

    pub fn get(&self, init: impl FnOnce() -> T) -> &'static T {
        self.0.lock().unwrap().get_or_insert_with(HashMap::new).entry(config()).or_insert_with(|| Box::leak(Box::new(init())))
    }
}

/// `RASTRUM_FONT_PATHS`: paths separated as in `PATH`.
pub fn env_paths() -> Vec<PathBuf> {
    std::env::var_os("RASTRUM_FONT_PATHS").map(|v| std::env::split_paths(&v).filter(|p| !p.as_os_str().is_empty()).collect()).unwrap_or_default()
}

/// Every font in the font paths, folders scanned recursively.
#[cfg(feature = "embed-typst")]
pub fn user_fonts() -> Vec<(FontPath, FontInfo)> {
    let mut out = vec![];
    for p in &config().paths {
        if p.is_dir() {
            out.extend(typst_kit::fonts::scan(p));
        } else if let Ok(data) = std::fs::read(p) {
            out.extend(FontInfo::iter(&data).enumerate().map(|(i, info)| (FontPath { path: p.clone(), index: i as u32 }, info)));
        } else {
            eprintln!("warning: font path {} does not exist", p.display());
        }
    }
    out
}

/// The system's fonts, scanned once; none if they are left out.
#[cfg(feature = "embed-typst")]
fn system_fonts() -> &'static [(PathBuf, FontInfo)] {
    if config().ignore_system {
        return &[];
    }
    static SYSTEM: OnceLock<Vec<(PathBuf, FontInfo)>> = OnceLock::new();
    SYSTEM.get_or_init(|| typst_kit::fonts::system().map(|(p, i)| (p.path, i)).collect())
}

/// The folders where SMuFL fonts keep their metadata
/// (`<folder>/<Font Name>/<font name>_metadata.json`), as the SMuFL
/// specification lists them for each system.
pub fn smufl_dirs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut v = vec![];
    if cfg!(target_os = "windows") {
        v.extend(env("LOCALAPPDATA").map(|d| d.join("SMuFL").join("Fonts")));
        v.extend(env("COMMONPROGRAMFILES").map(|d| d.join("SMuFL").join("Fonts")));
    } else if cfg!(target_os = "macos") {
        v.extend(env("HOME").map(|d| d.join("Library/Application Support/SMuFL/Fonts")));
        v.push(PathBuf::from("/Library/Application Support/SMuFL/Fonts"));
    } else {
        v.extend(env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("SMuFL/Fonts")));
        let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        v.extend(dirs.split(':').filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("SMuFL/Fonts")));
    }
    v
}

/// The user's font folder, which the system searches, as the installer has it.
fn user_font_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "windows") {
        env("LOCALAPPDATA").map(|d| d.join("Microsoft").join("Windows").join("Fonts"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Fonts"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("fonts/rastrum"))
    }
}

/// `rastrum fonts`: list the fonts there are to download, or install some.
pub fn command(install: Option<&[String]>) -> Result<(), String> {
    use crate::font_catalog::{self as catalog, Pack};
    let fonts = user_font_dir().ok_or("cannot find your font folder: HOME is not set")?;
    let smufl = smufl_dirs().into_iter().next().ok_or("cannot find your folder for SMuFL metadata")?;
    let Some(names) = install else {
        let state = |p: &'static Pack| if p.downloads(&fonts, &smufl).iter().all(|d| d.file.is_at(&d.dst)) { "installed".into() } else { catalog::megabytes(p.size()) };
        println!("Languages:");
        for b in &catalog::BUILT_IN_TEXT {
            println!("  {:<16} {:<24} {:<30} {:>9}", "", b.covers, b.family, "built in");
        }
        for l in catalog::LANGUAGES {
            println!("  {:<16} {:<24} {:<30} {:>9}", l.key, l.name, l.font.family, state(l.font));
        }
        println!("\nMusic fonts:");
        for b in &catalog::BUILT_IN_MUSIC {
            println!("  {:<16} {:<24} {} (built in)", "", b.covers, b.family);
        }
        for m in catalog::MUSIC_FONTS {
            println!("  {:<16} {:<24} {} ({})", m.key, m.name, m.summary, state(&m.pack));
        }
        println!("\nInstall them by the name in the first column: rastrum fonts install ja leland");
        return Ok(());
    };
    let (languages, music) = catalog::parse_any(names)?;
    let packs = catalog::language_packs(&languages);
    for pack in packs.iter().copied().chain(music.iter().map(|m| &m.pack)) {
        let files = pack.downloads(&fonts, &smufl);
        if files.iter().any(|d| !d.file.is_at(&d.dst)) {
            eprintln!("downloading {} ({})", pack.family, catalog::megabytes(pack.size()));
        }
        let mut new = false;
        for d in &files {
            new |= d.install(&crate::versions::download)?;
        }
        eprintln!("{} {}", pack.family, if new { format!("is in {}", fonts.display()) } else { "was already installed".into() });
    }
    for (title, lines) in catalog::advice(&packs, &music) {
        eprintln!("\n{title}\n{}", lines.join("\n"));
    }
    Ok(())
}

/// What to say of characters that no font has, which are drawn as boxes.
#[cfg(feature = "embed-typst")]
pub fn missing_characters(chars: &str) -> Option<rastrum_core::Diagnostic> {
    if chars.is_empty() {
        return None;
    }
    let need = crate::font_catalog::languages_for(chars);
    let shown: String = chars.chars().take(12).collect();
    let more = if chars.chars().count() > 12 { "…" } else { "" };
    let mut d = rastrum_core::Diagnostic::unlocated(rastrum_core::Severity::Warning, format!("no font has the characters `{shown}{more}`: they are drawn as boxes"));
    if config().ignore_system {
        d.help("the system's fonts are left out (`--ignore-system-fonts`): give a font that has them with `--font-path`");
        return Some(d);
    }
    if !need.languages.is_empty() {
        let keys: Vec<&str> = need.languages.iter().map(|l| l.key).collect();
        d.help(format!("install one: `rastrum fonts install {}`", keys.join(" ")));
    }
    if !need.han.is_empty() {
        let each: Vec<String> = need.han.iter().map(|l| format!("`{}` ({})", l.key, l.name)).collect();
        d.help(format!("install one for the language: `rastrum fonts install` with {}", each.join(", ")));
    }
    if !need.unknown.is_empty() {
        d.help(format!("install a font that has `{}`, or give one with `--font-path`", need.unknown.chars().take(12).collect::<String>()));
    }
    Some(d)
}

/// True if a music font setting is a file's path rather than a family name.
fn is_path(font: &str) -> bool {
    let lower = font.to_ascii_lowercase();
    font.contains('/') || font.contains('\\') || [".otf", ".ttf", ".otc", ".ttc", ".woff", ".woff2"].iter().any(|e| lower.ends_with(e))
}

/// The font file of a family, from the font paths, then the system.
#[cfg(feature = "embed-typst")]
fn find_family(family: &str) -> Option<(PathBuf, u32, String)> {
    let same = |i: &FontInfo| i.family.eq_ignore_ascii_case(family);
    // Prefer the upright, regular face of the family.
    let score = |i: &FontInfo| (i.variant.style != typst::text::FontStyle::Normal) as u32 * 2 + (i.variant.weight != typst::text::FontWeight::REGULAR) as u32;
    let user = user_fonts().into_iter().filter(|(_, i)| same(i)).min_by_key(|(_, i)| score(i)).map(|(p, i)| (p.path, p.index, i.family));
    user.or_else(|| system_fonts().iter().filter(|(_, i)| same(i)).min_by_key(|(_, i)| score(i)).map(|(p, i)| (p.clone(), 0, i.family.clone())))
}

/// The font file of a family, from the font paths, then the system: found
/// with fontdb when rastrum has no Typst of its own to scan fonts with.
#[cfg(not(feature = "embed-typst"))]
fn find_family(family: &str) -> Option<(PathBuf, u32, String)> {
    let mut user = fontdb::Database::new();
    for p in &config().paths {
        if p.is_dir() {
            user.load_fonts_dir(p);
        } else if p.is_file() {
            let _ = user.load_font_file(p);
        } else {
            eprintln!("warning: font path {} does not exist", p.display());
        }
    }
    static SYSTEM: OnceLock<fontdb::Database> = OnceLock::new();
    let system = SYSTEM.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    });
    let pick = |db: &fontdb::Database| {
        db.faces()
            .filter_map(|f| {
                let name = f.families.iter().map(|(n, _)| n).find(|n| n.eq_ignore_ascii_case(family))?;
                let fontdb::Source::File(path) = &f.source else { return None };
                // Prefer the upright, regular face of the family.
                let score = (f.style != fontdb::Style::Normal) as u32 * 2 + (f.weight != fontdb::Weight::NORMAL) as u32;
                Some((score, path.clone(), f.index, name.clone()))
            })
            .min_by_key(|(score, ..)| *score)
            .map(|(_, p, i, n)| (p, i, n))
    };
    pick(&user).or_else(|| if config().ignore_system { None } else { pick(system) })
}

/// The family name of a font file's first face.
fn family_of(data: &[u8]) -> String {
    #[cfg(feature = "embed-typst")]
    return FontInfo::new(data, 0).map(|i| i.family).unwrap_or_default();
    #[cfg(not(feature = "embed-typst"))]
    {
        let mut db = fontdb::Database::new();
        db.load_font_data(data.to_vec());
        let family = db.faces().next().and_then(|f| f.families.first().map(|(n, _)| n.clone())).unwrap_or_default();
        family
    }
}

/// The SMuFL metadata of a font: beside its file, then in the SMuFL folders.
fn find_metadata(font_file: &Path, family: &str) -> Option<PathBuf> {
    let stem = font_file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let dir = font_file.parent().unwrap_or(Path::new("."));
    let mut names = vec![];
    for base in [stem, family] {
        names.push(format!("{}_metadata.json", base.to_lowercase()));
        names.push(format!("{base}_metadata.json"));
        names.push(format!("{}_metadata.json", base.to_lowercase().replace(' ', "")));
    }
    names.push("metadata.json".into());
    let beside = names.iter().map(|n| dir.join(n)).find(|p| p.is_file());
    beside.or_else(|| smufl_dirs().into_iter().flat_map(|d| names.iter().map(move |n| d.join(family).join(n))).find(|p| p.is_file()))
}

/// Find and load the music font a score asks for. `base` is the main file's
/// folder, which paths in the score are relative to. `Ok(None)`: the score
/// uses Bravura, or the font was not found (the engraver then warns, W0016).
pub fn music_font(req: &MusicFontRequest, base: &Path) -> Result<Option<&'static MusicFont>, String> {
    if req.font.is_empty() {
        return Ok(None);
    }
    static CACHE: Mutex<Option<HashMap<(Arc<FontConfig>, String, String, Vec<String>, PathBuf), Option<&'static MusicFont>>>> = Mutex::new(None);
    let key = (config(), req.font.clone(), req.metadata.clone(), req.variations.clone(), base.to_path_buf());
    let variations = rastrum_core::glyphs::parse_variations(&req.variations).map_err(|e| format!("music.variations: {e}"))?;
    if let Some(hit) = CACHE.lock().unwrap().as_ref().and_then(|c| c.get(&key).copied()) {
        return Ok(hit);
    }
    let (file, family) = if is_path(&req.font) {
        let p = base.join(&req.font);
        if !p.is_file() {
            return Err(format!("music font file {} does not exist", p.display()));
        }
        (p, String::new())
    } else {
        match find_family(&req.font) {
            Some((p, _, family)) => (p, family),
            None => {
                CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, None);
                return Ok(None);
            }
        }
    };
    let data = std::fs::read(&file).map_err(|e| format!("cannot read music font {}: {e}", file.display()))?;
    crate::watch::depend_on([file.clone()]);
    let family = if family.is_empty() { family_of(&data) } else { family };
    let meta_path = if req.metadata.is_empty() {
        find_metadata(&file, &family)
    } else {
        let p = base.join(&req.metadata);
        if !p.is_file() {
            return Err(format!("SMuFL metadata file {} does not exist", p.display()));
        }
        Some(p)
    };
    let meta = match &meta_path {
        Some(p) => {
            crate::watch::depend_on([p.clone()]);
            Some(std::fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?)
        }
        None => None,
    };
    let font = rastrum_core::glyphs::load_instance(&data, meta.as_deref(), &variations).map_err(|e| format!("music font {}: {e}", file.display()))?;
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, Some(font));
    Ok(Some(font))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_has_its_own_fonts() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/bravura");
        let find = |paths: Vec<PathBuf>| {
            configure_project(FontConfig { paths, ignore_system: true });
            let req = MusicFontRequest { font: "Bravura".into(), ..Default::default() };
            music_font(&req, Path::new(".")).unwrap().is_some()
        };
        assert!(!find(vec![]));
        assert!(find(vec![assets.clone()]), "the font path is new");
        assert!(!find(vec![]), "and another project does not have it");
        static COUNT: PerConfig<usize> = PerConfig::new();
        let none = COUNT.get(|| config().paths.len());
        configure_project(FontConfig { paths: vec![assets], ignore_system: true });
        assert_eq!(*COUNT.get(|| config().paths.len()), none + 1);
    }

    #[cfg(feature = "embed-typst")]
    #[test]
    fn a_missing_font_is_named() {
        let help = |chars| missing_characters(chars).unwrap().help;
        assert!(missing_characters("").is_none());
        assert_eq!(help("しשل"), ["install one: `rastrum fonts install ja he ar`"]);
        assert!(help("月")[0].contains("`zh-hant` (Chinese (Traditional))"));
        assert!(help("🎻")[0].contains("🎻"));
    }

    #[test]
    fn paths_and_names() {
        assert!(is_path("fonts/Leland.otf"));
        assert!(is_path("Leland.otf"));
        assert!(!is_path("Leland"));
        assert!(!is_path("Finale Maestro"));
    }

    #[test]
    fn bravura_by_path_with_metadata_beside_it() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/bravura");
        let req = MusicFontRequest { font: "Bravura.otf".into(), ..Default::default() };
        let f = music_font(&req, &assets).unwrap().unwrap();
        assert_eq!(f.name, "Bravura");
        assert!(f.has_metadata, "found bravura_metadata.json beside the font");
        let missing = MusicFontRequest { font: "nope/Missing.otf".into(), ..Default::default() };
        let axis = MusicFontRequest { font: "Bravura.otf".into(), variations: vec!["wght: 500".into()], ..Default::default() };
        assert!(music_font(&axis, &assets).unwrap_err().contains("not a variable font"));
        assert!(music_font(&missing, &assets).is_err());
        assert!(music_font(&MusicFontRequest::default(), &assets).unwrap().is_none());
    }
}

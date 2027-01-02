//! The fonts the installer offers, and the steps that install them.

// The list is part of the `rastrum` command, which downloads fonts too
// (`rastrum fonts`) and is published without this crate.
#[allow(dead_code)]
#[path = "../../rastrum-cli/src/font_catalog.rs"]
mod catalog;

pub use catalog::*;

use crate::env::Env;
use crate::plan::{Action, Plan};

/// Add the steps for the chosen fonts.
pub fn plan(languages: &[&'static Language], music: &[&'static MusicFont], env: &Env, plan: &mut Plan) {
    let packs = language_packs(languages);
    for pack in packs.iter().copied().chain(music.iter().map(|m| &m.pack)) {
        // Each font is a group of its own: one failing leaves the others.
        plan.step(
            pack.family,
            format!("Install the font {} ({})", pack.family, megabytes(pack.size())),
            Action::Download { files: pack.downloads(&env.font_dir(), &env.smufl_dir()) },
        );
    }
    for (title, lines) in advice(&packs, music) {
        plan.note_lines(title, lines);
    }
}

/// The languages this computer is set to, among those offered.
pub fn detect() -> Vec<&'static Language> {
    let mut out: Vec<&'static Language> = Vec::new();
    for l in sys_locale::get_locales().filter_map(|tag| for_locale(&tag)) {
        if !out.iter().any(|o| o.key == l.key) {
            out.push(l);
        }
    }
    out
}

/// The language of a locale tag such as `ja-JP` or `zh-Hant-TW`.
fn for_locale(tag: &str) -> Option<&'static Language> {
    let tag = tag.to_ascii_lowercase().replace('_', "-");
    let mut parts = tag.split(['-', '.', '@']);
    let language = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    let key = match language {
        "zh" if rest.contains(&"hk") || rest.contains(&"mo") => "yue",
        "zh" if rest.contains(&"hans") => "zh-hans",
        "zh" if rest.contains(&"hant") || rest.contains(&"tw") => "zh-hant",
        "zh" => "zh-hans",
        // Punjabi in Pakistan is written in the Arabic script, as Urdu is.
        "pa" if rest.contains(&"arab") || rest.contains(&"pk") => "ur",
        other => other,
    };
    LANGUAGES.iter().find(|l| l.key == key)
}

/// `--languages`: tags or English names.
pub fn parse_languages(list: &[String]) -> Result<Vec<&'static Language>, String> {
    parse(list, LANGUAGES, detect, |l| (l.key, l.name))
        .map_err(|item| format!("unknown language `{item}` (--list-fonts lists them; Latin, Greek and Cyrillic need no extra font)"))
}

/// `--music-fonts`: keys or family names.
pub fn parse_music(list: &[String]) -> Result<Vec<&'static MusicFont>, String> {
    parse(list, MUSIC_FONTS, Vec::new, |m| (m.key, m.pack.family))
        .map_err(|item| format!("unknown music font `{item}` (choose from {})", MUSIC_FONTS.iter().map(|m| m.key).collect::<Vec<_>>().join(", ")))
}

/// The chosen entries, each once, in the catalogue's order; or the item that
/// is not one.
fn parse<T>(
    list: &[String],
    all: &'static [T],
    detected: impl Fn() -> Vec<&'static T>,
    names: impl Fn(&T) -> (&'static str, &'static str),
) -> Result<Vec<&'static T>, String> {
    let mut keys = Vec::new();
    for item in list.iter().map(|i| i.trim()) {
        match item {
            "" | "none" => {}
            "all" => keys.extend(all.iter().map(|t| names(t).0)),
            "detected" => keys.extend(detected().into_iter().map(|t| names(t).0)),
            _ => {
                let found = all.iter().map(&names).find(|(k, n)| k.eq_ignore_ascii_case(item) || n.eq_ignore_ascii_case(item));
                keys.push(found.ok_or_else(|| item.to_string())?.0);
            }
        }
    }
    Ok(all.iter().filter(|t| keys.contains(&names(t).0)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales() {
        let key = |t| for_locale(t).map(|l| l.key);
        assert_eq!(key("ja-JP"), Some("ja"));
        assert_eq!(key("ja_JP.UTF-8"), Some("ja"));
        assert_eq!(key("zh-CN"), Some("zh-hans"));
        assert_eq!(key("zh-TW"), Some("zh-hant"));
        assert_eq!(key("zh-Hant-HK"), Some("yue"));
        assert_eq!(key("pa-PK"), Some("ur"));
        assert_eq!(key("en-US"), None);
        assert_eq!(key("C"), None);
    }

    #[test]
    fn choices() {
        let list = |s: &str| s.split(',').map(String::from).collect::<Vec<_>>();
        let keys = |s| parse_languages(&list(s)).map(|v| v.iter().map(|l| l.key).collect::<Vec<_>>());
        assert_eq!(keys("Japanese,ar,ja").unwrap(), ["ar", "ja"]);
        assert_eq!(keys("none").unwrap(), [""; 0]);
        assert!(keys("klingon").is_err());
        assert_eq!(parse_music(&list("all")).unwrap().len(), MUSIC_FONTS.len());
        assert_eq!(parse_music(&list("Finale Maestro")).unwrap()[0].key, "finale-maestro");
    }
}

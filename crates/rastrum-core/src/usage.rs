//! How often things come up in scores: the one order in which completion
//! offers names and the generated references list them, most used first.
//!
//! Rastrum collects no statistics, so this is a judgement of what typical
//! scores need: what nearly every score has (a part, a key, a meter), then
//! what many have, then what belongs to one instrument or style. The
//! registries themselves stay in the order that suits their code.
//!
//! Every command and every element or style group has its place here (a test
//! says which is missing). Settings, instruments and papers that are not
//! listed follow the listed ones, in their registry's order.

use crate::commands::CommandDoc;
use crate::instruments::Instrument;
use crate::style::{GroupDoc, Style};

/// Commands by their first name. `p` stands for every dynamic. A category of
/// the command reference comes where its first command does.
pub const COMMANDS: &[&str] = &[
    // Nearly every score.
    "part", "key", "meter", "staff", "tempo", "set", "clef", "markup", "p", "<", ">", "!", "lyrics", "chords",
    // Many scores.
    "fermata", "tuplet", "mark", "voices", "partial", "volta", "cresc", "dim", "grace", "let", "break", "barline",
    "trill", "dynamic", "staccato", "accent", "tenuto", "marcato", "slur", "tie", "ottava", "ped", "pedup", "include", "global",
    "acciaccatura", "appoggiatura", "movement", "show", "segno", "coda", "breath", "slide", "dynamics", "line", "endline",
    "8va", "8vb", "cue", "bar-repeat", "slashes", "transpose", 
    "staccatissimo", "mordent", "turn", "prall", "upbow", "downbow", "instrument-change", "harmonic", "caesura", "tab",
    // Some scores.
    "fingering", "divisi", "notehead", "beam", "nobeam", "beamgroups", "autobeam", "capo", "tuning", "bend",
    "palm-mute", "let-ring", "vibrato", "attacca", "cadenza", "stopped", "open", "snap", "position", "sul", "barre",
    "rh", "lh", "hand", "15ma", "loco", "only", "ossia", "count", "bar-number", "bar-length", "vline", "prebend",
    "retake", "numerals", "figured-bass", "bellows-open", "bellows-close",
    // One object, one instrument.
    "note", "accidental", "rest", "dots", "stem", "flag", "chord-symbol", "lyric", "numeral", "figures", "pedals",
    "registration", "manual", "stops", "drawbars", "levers", "stop-jamb", "fingering-diagram", "extension", "salzedo",
];

/// What `#set` and `#show` name: elements, style groups, and `page`, `info`, ….
pub const RULES: &[&str] = &[
    // The score as a whole.
    "info", "page", "text", "layout", "staves", "spacing", "score", "part", "lead-sheet",
    // What nearly every score has.
    "bar-numbers", "names", "instrument-name", "tempo", "lyrics", "chords", "mark", "title", "composer", "markup", "dynamics",
    "beams", "slurs", "note", "notes", "accidentals", "cautionary", "clefs", "music", "barlines", "brackets", "articulations",
    "tuplets", "rests", "marks", "condense", "cresc", "lines", "line", "tab", "fingering", "cues",
    // Texts and signs of many scores.
    "subtitle", "arranger", "lyricist", "copyright", "page-number", "system-text", "metronome", "volta", "ottava",
    "movements", "movement-heading", "instrument-label", "instrument-change", "instruments", "player-label", "cue-label",
    "running-header", "part-name", "instrument", "opus", "dedication", "poet", "system-dividers", "noteheads",
    "divisi", "ossia", "transposition", "techniques", "slide", "capo", "tuning", "palm-mute", "let-ring", "bend",
    "harmonic", "slur-letter", "numerals", "figured-bass", "bar-repeats", "count", "polymeter", "free-meter", "tacet",
    // One instrument or style.
    "string-number", "pluck", "position", "barre", "sul", "hand", "pedals", "registration", "manual", "stops",
    "drawbars", "levers", "stop-jamb", "fingering-diagram", "extension", "scordatura", "modernist", "second-viennese",
    // The categories that hold the groups.
    "notation", "engraving",
];

/// The settings of a style group that are changed most. The others follow.
pub const SETTINGS: &[&str] = &[
    "page.size", "page.orientation", "page.staff-space", "page.margin-top", "page.margin-bottom", "page.margin-left",
    "page.margin-right", "page.page-numbers", "page.title-block", "page.system-gap", "page.justify", "page.title-page",
    "page.running-header", "page.binding",
    "layout.template", "layout.melody", "layout.bars-per-system", "layout.systems-per-page", "layout.page-turns", "layout.first-indent", "layout.indent",
    "text.font", "text.title-size", "text.lyric-size", "text.chord-size", "text.tempo-size", "text.expression-size", "text.name-size",
    "staves.gap", "staves.gap-within-part", "staves.hide-empty", "staves.color",
    "notes.notehead-scale", "notes.color",
    "accidentals.duration", "accidentals.scope",
    "cautionary.next-bar", "cautionary.other-octave", "cautionary.key-change",
    "beams.auto", "beams.max-slope", "beams.sixteenths-by-beat", "beams.beam-over-rests",
    "slurs.max-height",
    "dynamics.staff-distance", "dynamics.vocal-above", "dynamics.hairpin-opening",
    "chords.preset", "chords.system", "chords.place", "chords.part-scores", "chords.staff-distance", "chords.capo-chords",
    "chords.major-seventh", "chords.minor", "chords.root",
    "barlines.connect",
    "bar-numbers.show", "bar-numbers.interval", "bar-numbers.enclosure", "bar-numbers.size",
    "tuplets.bracket", "tuplets.number",
    "spacing.factor", "spacing.justify", "spacing.last-system-fill",
    "marks.rehearsal-enclosure", "marks.rehearsal-sequence", "marks.staff-distance",
    "lyrics.distance", "lyrics.verse-gap",
    "condense.enabled", "condense.hide-empty-staves", "condense.player-labels", "condense.groups",
    "cues.label", "cues.size", "cues.in-score", "cues.clef", "cues.transpose",
    "tab.show", "tab.rhythms", "tab.line-spacing", "tab.fret-size",
];

/// Instruments by id.
pub const INSTRUMENTS: &[&str] = &[
    "piano", "violin", "voice", "guitar", "flute", "cello", "viola", "clarinet", "trumpet", "alto-sax", "drums",
    "bass-guitar", "electric-guitar", "soprano", "alto", "tenor", "bass", "double-bass", "trombone", "horn", "oboe",
    "bassoon", "tenor-sax", "tuba", "timpani", "percussion", "organ", "harp", "ukulele", "piccolo", "recorder",
    "baritone-sax", "soprano-sax", "euphonium", "bass-clarinet", "english-horn", "baritone", "mezzo-soprano", "keyboard",
    "synth", "electric-piano", "mandolin", "banjo", "accordion", "harmonica", "snare-drum", "bass-drum", "cymbals", "glockenspiel",
    "xylophone", "vibraphone", "marimba", "triangle", "tambourine", "tubular-bells", "contrabassoon", "bass-trombone",
    "flugelhorn", "cornet", "clarinet-a", "clarinet-eb", "trumpet-c", "celesta", "harpsichord", "drawbar-organ",
    "jazz-guitar", "alto-flute", "bass-flute", "alto-recorder", "lever-harp", "lute", "countertenor", "bass-sax",
    "contrabass-clarinet", "bandoneon", "congas", "bongos", "cajon", "djembe", "timbales", "steelpan", "tin-whistle", "bagpipes",
    "sitar", "tabla", "oud", "erhu", "koto", "shakuhachi",
];

/// Paper sizes, by name or alias.
pub const PAPERS: &[&str] = &[
    "a4", "letter", "us-letter", "a3", "tabloid", "us-tabloid", "concert", "part", "9x12", "9.5x12.5", "auto", "legal", "us-legal", "b4", "b5", "a5",
    "ipad-pro-13", "ipad-pro-11", "ipad", "ipad-air", "ipad-air-11", "ipad-air-13", "ipad-pro-12.9", "ipad-mini",
    "galaxy-tab-s", "galaxy-tab-s-ultra", "surface-pro", "remarkable", "remarkable-2", "remarkable-pro",
    "remarkable-paper-pro", "kindle-scribe", "iso-b4", "jis-b4", "iso-b5", "jis-b5", "ledger", "b3", "iso-b3",
];

/// What attaches to a note with `-`: dynamics, hairpins and bowings.
pub const DYNAMICS: &[&str] = &[
    "p", "f", "mf", "mp", "pp", "ff", "<", ">", "!", "sfz", "fp", "ppp", "fff", "sf", "d", "u", "n", "sfp", "fz", "rf", "rfz",
];

/// Clefs, as `#clef` takes them.
pub const CLEFS: &[&str] = &["treble", "bass", "alto", "tenor", "treble_8", "auto", "percussion", "bass_8", "treble^8"];

/// Sort `items` by their place in `order`; those it does not name keep their
/// order, after the others.
pub fn sort<T>(items: &mut [T], order: &[&str], name: impl Fn(&T) -> &str) {
    items.sort_by_cached_key(|i| place(order, name(i)));
}

fn place(order: &[&str], name: &str) -> usize {
    order.iter().position(|o| *o == name).unwrap_or(usize::MAX)
}

/// Every command, most used first.
pub fn commands() -> Vec<&'static CommandDoc> {
    let mut v: Vec<_> = crate::commands::COMMANDS.iter().collect();
    sort(&mut v, COMMANDS, |c| c.name());
    v
}

/// The style groups and the settings in each, most used first.
pub fn style_docs() -> Vec<GroupDoc> {
    let mut v = Style::docs();
    sort(&mut v, RULES, |g| rule_of_group(g.key));
    for g in &mut v {
        sort(&mut g.settings, SETTINGS, |s| &s.key);
    }
    v
}

/// A style group's name in [`RULES`]: that of its element, if it has another.
fn rule_of_group(key: &'static str) -> &'static str {
    crate::rules::element(key).map_or(key, |e| e.name)
}

/// Every element, most used first.
pub fn elements() -> Vec<&'static crate::rules::Element> {
    let mut v: Vec<_> = crate::rules::ELEMENTS.iter().collect();
    sort(&mut v, RULES, |e| e.name);
    v
}

/// Every name a set rule takes, most used first.
pub fn rules() -> Vec<&'static str> {
    let mut v = crate::rules::all_names();
    sort(&mut v, RULES, |n| n);
    v
}

/// Every instrument, most used first.
pub fn instruments() -> Vec<&'static Instrument> {
    let mut v: Vec<_> = crate::instruments::INSTRUMENTS.iter().collect();
    sort(&mut v, INSTRUMENTS, |i| i.id);
    v
}

/// Every instrument by family, for a list to look one up in: the families,
/// and the instruments of each, most used first.
pub fn instruments_by_family() -> Vec<&'static Instrument> {
    let mut v = instruments();
    let mut families = vec![];
    for i in &v {
        if !families.contains(&i.family) {
            families.push(i.family);
        }
    }
    v.sort_by_key(|i| families.iter().position(|f| *f == i.family));
    v
}

/// Every paper size, most used first.
pub fn papers() -> Vec<(&'static str, f64, f64)> {
    let mut v = crate::style::PAPERS.to_vec();
    sort(&mut v, PAPERS, |p| p.0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each name of a list is in the registry, once.
    fn known(list: &[&str], all: &[&str]) {
        for (i, n) in list.iter().enumerate() {
            assert!(all.contains(n), "`{n}` does not exist");
            assert!(!list[..i].contains(n), "`{n}` is listed twice");
        }
    }

    #[test]
    fn every_command_and_rule_has_a_place() {
        let commands: Vec<&str> = crate::commands::COMMANDS.iter().map(|c| c.name()).collect();
        known(COMMANDS, &commands);
        let missing: Vec<_> = commands.iter().filter(|n| !COMMANDS.contains(n)).collect();
        assert!(missing.is_empty(), "place these in usage::COMMANDS by how often scores use them: {missing:?}");
        let rules = crate::rules::all_names();
        known(RULES, &rules);
        let missing: Vec<_> = rules.iter().filter(|n| !RULES.contains(n)).collect();
        assert!(missing.is_empty(), "place these in usage::RULES by how often scores use them: {missing:?}");
    }

    #[test]
    fn the_other_lists_name_what_exists() {
        known(SETTINGS, &Style::keys().iter().map(String::as_str).collect::<Vec<_>>());
        known(INSTRUMENTS, &crate::instruments::INSTRUMENTS.iter().map(|i| i.id).collect::<Vec<_>>());
        known(PAPERS, &crate::style::PAPERS.iter().map(|p| p.0).chain(crate::style::PAPER_ALIASES.iter().copied()).chain(["auto"]).collect::<Vec<_>>());
        known(DYNAMICS, &crate::commands::DYNAMICS.iter().copied().chain(["<", ">", "!", "d", "u"]).collect::<Vec<_>>());
        known(CLEFS, &crate::instruments::ClefKind::NAMES.iter().map(|c| c.0).chain(["auto"]).collect::<Vec<_>>());
    }

    /// Sorting loses nothing, and families stay together.
    #[test]
    fn sorted_lists_are_whole() {
        assert_eq!(commands().len(), crate::commands::COMMANDS.len());
        assert_eq!(papers().len(), crate::style::PAPERS.len());
        assert_eq!(style_docs().iter().map(|g| g.settings.len()).sum::<usize>(), Style::keys().len());
        let list = instruments_by_family();
        assert_eq!(list.len(), crate::instruments::INSTRUMENTS.len());
        let mut families: Vec<_> = list.iter().map(|i| i.family).collect();
        families.dedup();
        let runs = families.len();
        families.sort_by_key(|f| format!("{f:?}"));
        families.dedup();
        assert_eq!(runs, families.len());
    }
}

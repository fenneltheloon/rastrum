//! Inlay hints: what the compiler knows, shown in the source.
//!
//! - **Bar numbers** before the first note of each bar (`m.5`).
//! - **Pitches** after each note, with accidentals from the key and the
//!   octave the relative entry chose (`F♯4`).
//! - **Durations** after notes written without one, which carry over the
//!   note before's (`8`).

use rastrum_core::analysis::EventInfo;

/// Which hints to show. Each editor exposes these as settings.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HintConfig {
    /// `every` bar, the first bar on each source `line`, or `off`.
    pub bar_numbers: String,
    /// The text before a bar number: `m.` gives `m.5`.
    pub bar_prefix: String,
    pub pitches: bool,
    pub durations: bool,
}

impl Default for HintConfig {
    fn default() -> Self {
        HintConfig { bar_numbers: "every".into(), bar_prefix: "m.".into(), pitches: false, durations: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HintKind {
    BarNumber,
    Pitch,
    Duration,
}

/// One hint: text shown at a byte offset.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Hint {
    pub offset: usize,
    pub label: String,
    pub kind: HintKind,
    pub tooltip: String,
    /// Space before / after the label.
    pub pad_left: bool,
    pub pad_right: bool,
}

/// The hints for one file, from its analysis events, within `range`.
pub fn inlay_hints(text: &str, events: &[EventInfo], config: &HintConfig, range: std::ops::Range<usize>) -> Vec<Hint> {
    let mut out = vec![];
    let mut last_line = 0usize;
    for e in events {
        if e.start < range.start || e.start > range.end || e.end > text.len() {
            continue;
        }
        let first_on_line = e.line != last_line;
        if e.bar_start && e.voice == 1 && (config.bar_numbers == "every" || (config.bar_numbers == "line" || config.bar_numbers == "lines") && first_on_line) {
            out.push(Hint {
                offset: e.start,
                label: format!("{}{}", config.bar_prefix, e.bar),
                kind: HintKind::BarNumber,
                tooltip: format!("bar {}{}", e.bar, if e.movement > 0 { format!(" of movement {}", e.movement) } else { String::new() }),
                pad_left: false,
                pad_right: true,
            });
        }
        if e.bar_start && e.voice == 1 {
            last_line = e.line;
        }
        let written = &text[e.start..e.end];
        if config.durations && !e.split && matches!(e.kind, "note" | "rest" | "spacer" | "slash") && !has_duration(written, e.kind) {
            out.push(Hint { offset: pitch_end(written, e.kind) + e.start, label: e.duration.clone(), kind: HintKind::Duration, tooltip: format!("{} (carried over)", e.duration_name), pad_left: false, pad_right: false });
        }
        if config.pitches && e.kind == "note" && !e.pitches.is_empty() {
            let mut tip = e.pitches.join(" ");
            if !e.written.is_empty() {
                tip = format!("sounds {tip}, written {}", e.written.join(" "));
            }
            out.push(Hint { offset: e.end, label: e.pitches.join(" "), kind: HintKind::Pitch, tooltip: tip, pad_left: true, pad_right: true });
        }
    }
    out.sort_by_key(|h| h.offset);
    out
}

/// True if a note as written gives its duration (`c4`, `<c e>2.`, `r8`).
fn has_duration(written: &str, kind: &str) -> bool {
    let w = written.trim();
    // A full-bar spacer (`S`, `*4`) and a bare duration in a line of spacers
    // (`2`) need no hint.
    if kind == "spacer" && w.starts_with(|c: char| c.is_ascii_digit() || c == '*' || c == 'S') {
        return true;
    }
    // Tab notes (`2v4`) start with a fret number.
    if kind == "note" && w.starts_with(|c: char| c.is_ascii_digit()) {
        return w.split_whitespace().count() > 1;
    }
    let rest = &w[pitch_end(w, kind).min(w.len())..];
    rest.starts_with(|c: char| c.is_ascii_digit())
}

/// Where a note's pitch (or a chord's `>`) ends in its text.
fn pitch_end(written: &str, kind: &str) -> usize {
    let b = written.as_bytes();
    if b.first() == Some(&b'<') {
        return written.find('>').map_or(written.len(), |i| i + 1);
    }
    let mut i = 0;
    if kind != "note" {
        // `r`, `s`, `/`
        return 1.min(b.len());
    }
    if i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    // A tab note (`12v4`) starts with its fret.
    while i < b.len() && b[0].is_ascii_digit() && b[i].is_ascii_digit() {
        i += 1;
    }
    while i < b.len() && matches!(b[i], b's' | b'f' | b'n' | b'#' | b'x' | b'b' | b'!' | b'?' | b'\'' | b',') {
        i += 1;
    }
    // `cv3`: the string is part of it.
    if b[i..].starts_with(b"v") && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_numbers_pitches_and_durations() {
        let src = "#key(d, major)\n#meter(3/4)\n#part(flute)[ f'4 g8 a b4 |\n  b2. | <d f>2 r ]";
        let a = rastrum_core::analysis::analyze(src, &rastrum_core::source::no_loader, &Default::default());
        let config = HintConfig { pitches: true, durations: true, ..Default::default() };
        let h = inlay_hints(src, &a.events, &config, 0..src.len());
        let show: Vec<(String, &str)> = h.iter().map(|h| (h.label.clone(), &src[h.offset..])).map(|(l, s)| (l, &s[..s.len().min(3)])).collect();
        assert!(show.contains(&("m.1".to_string(), "f'4")), "{show:?}");
        assert!(show.contains(&("m.2".to_string(), "b2.")));
        assert!(show.contains(&("m.3".to_string(), "<d ")));
        assert!(h.iter().any(|h| h.kind == HintKind::Pitch && h.label == "F♯5"));
        // `a` carries over the eighth.
        let durs: Vec<&str> = h.iter().filter(|h| h.kind == HintKind::Duration).map(|h| h.label.as_str()).collect();
        // The rest is split at the barline, so its duration is not one value.
        assert_eq!(durs, ["8"]);
        let lines = inlay_hints(src, &a.events, &HintConfig { bar_numbers: "line".into(), ..Default::default() }, 0..src.len());
        assert_eq!(lines.iter().map(|h| h.label.as_str()).collect::<Vec<_>>(), ["m.1", "m.2"]);
    }

    #[test]
    fn spacers_without_s_need_no_duration_hint() {
        let src = "#part(flute)[ #dynamics[ 2-p 2 | S | *2 | s4 s s2 ] c1 | c1 | c1 | c1 | c1 ]";
        let a = rastrum_core::analysis::analyze(src, &rastrum_core::source::no_loader, &Default::default());
        let config = HintConfig { durations: true, ..Default::default() };
        let h = inlay_hints(src, &a.events, &config, 0..src.len());
        let durs: Vec<(&str, usize)> = h.iter().filter(|h| h.kind == HintKind::Duration).map(|h| (h.label.as_str(), h.offset)).collect();
        // Only the `s` that carries over its quarter.
        assert_eq!(durs, [("4", src.find("s s2").unwrap() + 1)]);
    }

    /// The text with its hints in it, in braces.
    fn hinted(src: &str) -> String {
        let a = rastrum_core::analysis::analyze(src, &rastrum_core::source::no_loader, &Default::default());
        let config = HintConfig { bar_numbers: "off".into(), pitches: true, durations: true, ..Default::default() };
        let mut out = src.to_string();
        for h in inlay_hints(src, &a.events, &config, 0..src.len()).iter().rev() {
            out.insert_str(h.offset, &format!("{{{}}}", h.label));
        }
        out
    }

    #[test]
    fn hints_go_after_accidentals_and_strings() {
        assert_eq!(hinted("#part(flute)[ c4 fs gf bff cx, f# bb fs! ]"), "#part(flute)[ c4{C5} fs{4}{F♯5} gf{4}{G♭5} bff{4}{B𝄫5} cx,{4}{C𝄪5} f#{4}{F♯5} bb{4}{B♭5} fs!{4}{F♯5} ]");
        assert_eq!(hinted("#part(guitar)[ c4v3 d ev2 <cv3 ev2> ]"), "#part(guitar)[ c4v3{C4} d{4}{D4} ev2{4}{E4} <cv3 ev2>{4}{C4 E4} ]");
        assert_eq!(hinted("#part(guitar)[ 2v4 8 0v3 12v3 xv3 ]"), "#part(guitar)[ 2v4 8{E3} 0v3{8}{G3} 12v3{8}{G4} xv3{8}{G3} ]");
    }
}

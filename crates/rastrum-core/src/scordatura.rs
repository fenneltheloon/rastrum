//! The strings of bowed instruments: their tunings and scordatura, `#tuning`.
//!
//! A player reads a retuned instrument in one of two ways (Gould, *Behind
//! Bars*, "Scordatura", pp. 424–425): at sounding pitch, or as it is fingered,
//! as if the strings had their usual tuning. Where every string is moved by
//! the same interval (solo tuning on the double bass, the viola of Mozart's
//! K. 364) fingered notation is a transposition like any other, and follows
//! the same rules in parts and in scores. Otherwise it depends on the string
//! each note is played on, which is chosen here and marked where the notation
//! does not say it by itself.

use crate::fretted::{self, FretPrefs, Tuning};
use crate::instruments::Instrument;
use crate::model::{assign_frets, capo_interval, EvKind, Event, Frets, FretsById, Head, Part, Staff, Voice};
use crate::pitch::{Frac, Interval, Pitch};
use crate::style::Style;

/// Tunings with fingerings of their own, which are read at sounding pitch:
/// what they are to an instrument is not a retuning of its usual strings.
const OWN: &[&str] = &[
    "standard", "five-string", "five-string-low-c", "five-string-high-c", "six-string", "high-c", "three-string", "three-string-fifths",
    "viennese", "viennese-four-string", "fifths", "fifths-five-string",
];

fn sounds(t: &Tuning) -> Vec<i32> {
    t.strings.iter().map(|s| s.open.semitones()).collect()
}

/// The tuning that `t` is fingered as, and how many semitones every string is
/// above it: 0 where they are not all moved alike.
pub(crate) fn fingered_as(instrument: &str, t: &Tuning) -> (Tuning, i32) {
    let own: Vec<Tuning> = OWN.iter().filter_map(|n| fretted::preset(instrument, n)).collect();
    let now = sounds(t);
    if let Some(b) = own.iter().find(|b| sounds(b) == now) {
        return (b.clone(), 0);
    }
    let like = || own.iter().filter(|b| b.len() == t.len());
    let moved = like().filter_map(|b| {
        let by = now[0] - sounds(b)[0];
        sounds(b).iter().zip(&now).all(|(a, n)| n - a == by).then_some((b, by))
    });
    // The first is the more usual one; no one tunes far from it.
    if let Some((b, by)) = moved.min_by_key(|m| if m.1.abs() <= 4 { 0 } else { m.1.abs() }) {
        return (b.clone(), by);
    }
    (like().next().unwrap_or(t).clone(), 0)
}

/// An interval of `semis` semitones, as transpositions are named.
pub(crate) fn interval(semis: i32) -> Interval {
    let iv = capo_interval(semis.unsigned_abs() as u8);
    if semis < 0 { iv.neg() } else { iv }
}

/// A bowed instrument retuned as a whole: from when, and the interval from
/// fingered to sounding pitch.
#[derive(Clone, Debug, Hash)]
pub struct Retuned {
    pub instrument: &'static str,
    pub from: Frac,
    pub by: Interval,
}

/// When the strings of each instrument are all moved alike, where the
/// notation follows (`scordatura.notation`).
pub(crate) fn retuned(bowed: &FretsById, style: &Style) -> Vec<Retuned> {
    if style.scordatura.notation == "sounding" {
        return vec![];
    }
    let all = bowed.iter().flat_map(|(id, f)| f.tunings.iter().map(move |t| (*id, t)));
    all.map(|(id, (from, t))| Retuned { instrument: id, from: *from, by: interval(fingered_as(id, t).1) }).collect()
}

/// Whether notes are written as fingered on strings that are not all moved
/// alike.
fn by_string(instrument: &str, t: &Tuning, style: &Style) -> bool {
    let (usual, by) = fingered_as(instrument, t);
    style.scordatura.notation == "fingered" && by == 0 && usual.len() == t.len() && sounds(&usual) != sounds(t)
}

impl Part {
    /// The strings of `inst`, a bowed instrument of the player, at `t`.
    pub fn bowed_at(&self, inst: &Instrument, t: Frac) -> Option<Tuning> {
        self.bowed.iter().find(|b| b.0 == inst.id)?.1.tuning_at(t)
    }

    /// Whether `#tuning` has set the strings of `inst` by `t`.
    pub(crate) fn tuned_by(&self, inst: &Instrument, t: Frac) -> bool {
        self.bowed.iter().any(|b| b.0 == inst.id && b.1.tunings.iter().any(|x| x.0 <= t))
    }

    /// The transposition `inst` is written in at `t`: its own and that of its
    /// strings, or in a concert score only its octave displacement.
    pub(crate) fn transposition(&self, inst: &Instrument, t: Frac, concert: bool) -> Interval {
        let own = crate::model::used_transposition(inst, concert);
        if concert { own } else { own.add(self.retuned_by(inst, t)) }
    }

    fn retuned_by(&self, inst: &Instrument, t: Frac) -> Interval {
        self.retuned.iter().rev().find(|r| r.instrument == inst.id && r.from <= t).map_or(Interval::UNISON, |r| r.by)
    }

    /// When the written pitch may change because strings are retuned.
    pub(crate) fn retunings(&self) -> impl Iterator<Item = Frac> + '_ {
        self.retuned.iter().map(|r| r.from)
    }

    /// What decides how the music is written for its strings: players whose
    /// strings differ in this do not share a staff.
    pub(crate) fn read_as(&self, t: Frac, concert: bool, style: &Style) -> (Interval, Option<Tuning>) {
        let inst = self.instrument_at(t);
        (if concert { Interval::UNISON } else { self.retuned_by(inst, t) }, self.bowed_at(inst, t).filter(|x| !concert && by_string(inst.id, x, style)))
    }

    /// The bowed instruments in hand, with their tunings: when each tuning
    /// starts, the instrument and where it is written.
    pub(crate) fn bowed_tunings(&self) -> impl Iterator<Item = (Frac, &'static str, &Tuning)> + '_ {
        self.bowed.iter().flat_map(move |(id, f)| f.tunings.iter().filter(move |t| self.instrument_at(t.0).id == *id).map(move |t| (t.0, *id, &t.1)))
    }
}

/// How a tuning is announced.
pub(crate) enum Label {
    Text(String),
    /// The open strings, highest first, on a small staff with words before it.
    Strings { words: String, open: Vec<Pitch>, instrument: &'static str },
}

/// The name of a tuning, in words.
fn words(id: &str, t: &Tuning, style: &Style) -> String {
    let set = style.scordatura.text.as_str();
    if set != "auto" {
        return set.into();
    }
    let (usual, by) = fingered_as(id, t);
    let is = |n: &str| fretted::preset(id, n).is_some_and(|p| sounds(&p) == sounds(t));
    match id {
        "double-bass" if by == 2 => "Solo tuning",
        "double-bass" if is("viennese") || is("viennese-four-string") => "Viennese tuning",
        _ if by == 0 && sounds(&usual) == sounds(t) => "Tuning",
        _ => "Scordatura",
    }
    .into()
}

/// The tunings to announce over a part's first staff. At the start, strings
/// added to or missing from the usual ones, and an extension, are the
/// player's business; later, the strings that change are named.
pub(crate) fn labels(part: &Part, style: &Style) -> Vec<(Frac, Label)> {
    let how = style.scordatura.label.as_str();
    if how == "none" {
        return vec![];
    }
    let mut out = vec![];
    for (t, id, now) in part.bowed_tunings() {
        let Some(standard) = fretted::standard_tuning(id) else { continue };
        let all = |t: &Tuning| format!("{}: {}", words(id, t, style), t.names().join(" ")).trim_start_matches(": ").to_string();
        if t.is_zero() {
            let (a, b) = (sounds(now), sounds(&standard));
            if a.iter().all(|s| b.contains(s)) || b.iter().all(|s| a.contains(s)) {
                continue;
            }
            let strings = || Label::Strings { words: words(id, now, style), open: now.strings.iter().map(|s| s.open).collect(), instrument: id };
            out.push((t, if how == "text" { Label::Text(changed(&standard, now).filter(|_| fingered_as(id, now).1 == 0).unwrap_or_else(|| all(now))) } else { strings() }));
            continue;
        }
        let before = part.bowed.iter().find(|b| b.0 == id).and_then(|b| b.1.tunings.iter().rev().find(|x| x.0 < t)).map_or(&standard, |x| &x.1);
        let moved = sounds(before).iter().zip(&sounds(now)).filter(|(a, b)| a != b).count();
        if sounds(before) != sounds(now) {
            // Every string back where it was needs no list.
            let back = sounds(now) == sounds(&standard) && (moved > 2 || before.len() != now.len());
            out.push((t, Label::Text(if back { "Standard tuning".into() } else { changed(before, now).unwrap_or_else(|| all(now)) })));
        }
    }
    out.sort_by_key(|l| l.0);
    out
}

/// The strings that differ, `IV = E♭`, if there are as many as before.
fn changed(before: &Tuning, now: &Tuning) -> Option<String> {
    (before.len() == now.len()).then(|| {
        let both = before.strings.iter().zip(&now.strings).enumerate().rev();
        both.filter(|(_, (a, b))| a.open.semitones() != b.open.semitones())
            .map(|(i, (_, b))| format!("{} = {}", crate::fingering::roman(i as u32 + 1), fretted::pitch_class_name(b.open)))
            .collect::<Vec<_>>()
            .join("  ")
    })
}

/// The string a passage is marked to be played on (`#sul(g)[ … ]`), by
/// number. Strings go by what they are tuned to, or are usually.
pub(crate) fn string_named(written: &str, inst: &Instrument, tuning: Option<&Tuning>) -> Option<u8> {
    if let Ok(n) = written.parse() {
        return Some(n);
    }
    let mut c = written.chars();
    let name = format!("{}{}", c.next()?.to_ascii_uppercase(), match crate::pitch::parse_alter(c.as_str()).filter(|_| written.len() > 1) {
        Some(1) => "♯",
        Some(-1) => "♭",
        _ => "",
    });
    let standard = fretted::standard_tuning(inst.id).filter(|_| fretted::is_bowed(inst.id));
    let of = |t: &Tuning| t.strings.iter().position(|s| fretted::pitch_class_name(s.open) == name).map(|i| i as u8 + 1);
    tuning.and_then(of).or_else(|| standard.as_ref().and_then(of))
}

/// Where notes are written as fingered and the strings are not all moved
/// alike: choose each note's string, find the interval from its sounding to
/// its fingered pitch, and mark the strings the notation does not imply.
pub(crate) fn finger(part: &Part, staves: &mut [Staff], style: &Style) {
    if style.scordatura.notation != "fingered" || part.bowed.iter().all(|b| b.1.tunings.is_empty()) {
        return;
    }
    // The tunings that matter, over time.
    let none = || Tuning { strings: vec![], frets: 0, extension: None };
    let mut times: Vec<Frac> = part.changes.iter().map(|c| c.time).chain(part.bowed.iter().flat_map(|b| b.1.tunings.iter().map(|t| t.0))).collect();
    times.push(Frac::ZERO);
    times.sort();
    times.dedup();
    let now = |t: Frac| {
        let inst = part.instrument_at(t);
        part.bowed_at(inst, t).filter(|x| by_string(inst.id, x, style)).unwrap_or_else(none)
    };
    let strings = Frets { tunings: times.into_iter().map(|t| (t, now(t))).collect(), ..Default::default() };
    if strings.tunings.iter().all(|t| t.1.len() == 0) {
        return;
    }
    for st in staves[part.staves.clone()].iter_mut().filter(|st| st.tab.is_none() && !st.percussion) {
        staff(part, st, &strings, style);
    }
}

fn staff(part: &Part, st: &mut Staff, strings: &Frets, style: &Style) {
    // What a passage or a harmonic says of the string.
    for v in st.voices.iter_mut().filter(|v| !v.cue) {
        let sul: Vec<(usize, usize, String)> = v.text_lines.iter().filter(|l| l.role == "sul").map(|l| (l.start, l.end, l.label.clone())).collect();
        for (ei, e) in v.events.iter_mut().enumerate() {
            let Some(tuning) = strings.tuning_at(e.time) else { continue };
            let on = sul.iter().find(|s| s.0 <= ei && ei <= s.1).and_then(|s| string_named(&s.2, part.instrument_at(e.time), Some(&tuning)));
            for h in e.heads.iter_mut().filter(|h| h.string.is_none()) {
                let natural = h.harm.as_ref().filter(|m| m.natural).and_then(|m| tuning.strings.iter().position(|s| s.open.semitones() == m.base.semitones()));
                h.string = natural.map(|i| i as u8 + 1).or(on);
            }
        }
    }
    // The hand covers about a fourth on a violin, and less on larger ones.
    let span = match part.instrument.id {
        "violin" | "viola" => 5,
        "cello" => 4,
        _ => 2,
    };
    let mut played: Vec<Voice> = st.voices.iter().filter(|v| !v.cue).cloned().collect();
    assign_frets(&mut played.iter_mut().collect::<Vec<_>>(), strings, FretPrefs { max_span: span, prefer_open: true }, &style.noteheads.shape);
    for (v, chosen) in st.voices.iter_mut().filter(|v| !v.cue).zip(&played) {
        let sul: Vec<(usize, usize)> = v.text_lines.iter().filter(|l| l.role == "sul").map(|l| (l.start, l.end)).collect();
        // The string of the note before, if it had to be marked.
        let mut marked: Option<Vec<u8>> = None;
        for (ei, (e, c)) in v.events.iter_mut().zip(&chosen.events).enumerate() {
            let Some(tuning) = strings.tuning_at(e.time).filter(|_| e.kind == EvKind::Note) else { continue };
            let usual = fingered_as(part.instrument_at(e.time).id, &tuning).0;
            for (g, cg) in e.graces.iter_mut().zip(&c.graces) {
                place(&mut g.heads, &cg.heads, &tuning, &usual);
            }
            let on = place(&mut e.heads, &c.heads, &tuning, &usual);
            let implied = implied(e, &usual);
            let plain = on == implied;
            let say = match style.scordatura.strings.as_str() {
                "always" => true,
                "never" => false,
                // And where a passage on a marked string ends.
                _ => !plain || marked.as_ref().is_some_and(|m| *m != on),
            };
            let said = sul.iter().any(|s| s.0 <= ei && ei <= s.1);
            if say && !said && !e.tie_in {
                for (h, s) in e.heads.iter_mut().zip(&on) {
                    h.string = Some(*s);
                    h.string_written = true;
                }
            }
            marked = (!plain).then_some(on);
        }
    }
}

/// Set how far each note is from its fingered pitch. Returns their strings.
fn place(heads: &mut [Head], chosen: &[Head], tuning: &Tuning, usual: &Tuning) -> Vec<u8> {
    let mut on: Vec<u8> = vec![];
    for (h, c) in heads.iter_mut().zip(chosen) {
        // A chord no hand can play still has a string for each note, if it can.
        let free = |i: usize| !on.contains(&(i as u8 + 1)) && !chosen.iter().any(|c| c.fret.is_some_and(|f| f.string == i as u8 + 1));
        let reach = |i: &usize| tuning.strings[*i].open.semitones() <= h.pitch.semitones();
        let all = || (0..tuning.len()).filter(reach);
        let highest = || all().find(|i| free(*i)).or_else(|| all().next()).unwrap_or(tuning.len() - 1) as u8 + 1;
        let s = c.fret.map(|f| f.string).or(h.string).filter(|s| (1..=tuning.len()).contains(&(*s as usize))).unwrap_or_else(highest);
        let i = s as usize - 1;
        h.fingered = Some(Interval::between(tuning.strings[i].open, usual.strings[i].open));
        on.push(s);
    }
    on
}

/// The strings a player takes the fingered notes of `e` on without being told:
/// each on the highest string that has it, and no two on one.
fn implied(e: &Event, usual: &Tuning) -> Vec<u8> {
    let pitch = |h: &Head| h.pitch.semitones() + h.fingered.map_or(0, |iv| iv.semis);
    let mut order: Vec<usize> = (0..e.heads.len()).collect();
    order.sort_by_key(|&i| -pitch(&e.heads[i]));
    let mut out = vec![0; e.heads.len()];
    let mut next = 0;
    for i in order {
        let first = usual.strings.iter().position(|s| s.open.semitones() <= pitch(&e.heads[i])).unwrap_or(usual.len() - 1);
        let s = first.max(next);
        out[i] = s as u8 + 1;
        next = s + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engrave, Options};

    fn score(src: &str, opts: &Options) -> crate::model::Built {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let style = crate::resolve_style(&doc, &sources, opts, &mut diags);
        let s = crate::model::build(&sources, &doc, opts, &style, &mut diags);
        let errors: Vec<_> = diags.iter().filter(|d| d.severity == crate::Severity::Error).map(|d| d.message.clone()).collect();
        assert!(errors.is_empty(), "{src}: {errors:?}");
        s
    }

    /// The notes of the first voice as written, with the strings marked.
    fn written(src: &str, opts: &Options) -> Vec<String> {
        let s = score(src, opts);
        let strings = |h: &Head| h.fingers.iter().filter(|f| f.role == "string-number").map(|f| match &f.parts[0] { crate::fingering::Part::Text(t) => format!(":{t}"), _ => String::new() }).collect::<String>();
        s.staves[0].voices[0].events.iter().filter(|e| e.kind == EvKind::Note).map(|e| e.heads.iter().map(|h| format!("{}{}", h.written.name(), strings(h))).collect::<Vec<_>>().join("+")).collect()
    }

    fn here(src: &str) -> Vec<String> {
        written(src, &Options::default())
    }

    fn codes(src: &str) -> Vec<&'static str> {
        engrave(src, &Options::default()).unwrap().diagnostics.iter().map(|d| d.code).collect()
    }

    fn told(src: &str) -> Vec<String> {
        let s = score(src, &Options::default());
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let style = crate::resolve_style(&doc, &sources, &Options::default(), &mut diags);
        labels(&s.parts[0], &style)
            .into_iter()
            .map(|(_, l)| match l {
                Label::Text(t) => t,
                Label::Strings { words, open, .. } => format!("{words} [{}]", open.iter().rev().map(|p| p.name()).collect::<Vec<_>>().join(" ")),
            })
            .collect()
    }

    #[test]
    fn every_preset_is_known_for_what_it_is() {
        let of = |id: &str, name: &str| {
            let t = fretted::preset(id, name).unwrap_or_else(|| panic!("{id} {name}"));
            let (usual, by) = fingered_as(id, &t);
            (usual.names().join(""), by)
        };
        assert_eq!(of("double-bass", "solo"), ("EADG".into(), 2));
        assert_eq!(of("double-bass", "solo-c-extension"), ("EADG".into(), 2));
        assert_eq!(of("double-bass", "solo-five-string"), ("BEADG".into(), 2));
        assert_eq!(of("double-bass", "high-c"), ("ADGC".into(), 0));
        assert_eq!(of("double-bass", "viennese").1, 0);
        assert_eq!(of("double-bass", "drop-d"), ("EADG".into(), 0));
        assert_eq!(of("viola", "half-step-up"), ("CGDA".into(), 1));
        assert_eq!(of("violin", "whole-step-down"), ("GDAE".into(), -2));
        for (id, name, _) in fretted::all_presets() {
            assert!(fretted::preset(id, name).is_some(), "{id} {name}");
        }
    }

    #[test]
    fn a_retuned_instrument_transposes() {
        // D major sounds; the player reads C major, an octave and a tone up.
        let src = "#key(d, major)\n#part(double-bass)[ #tuning(preset: solo) d1 | fs1 |. ]";
        let s = score(src, &Options::default());
        assert_eq!(s.staves[0].keys[0].fifths(), 0);
        let w = here(src);
        // The same rules as for any transposing instrument: a concert score
        // keeps the octave only.
        let concert = Options { transpose: Some("concert".into()), ..Options::default() };
        let c = written(src, &concert);
        assert_eq!(score(src, &concert).staves[0].keys[0].fifths(), 2);
        assert!(w[0].starts_with('c') && c[0].starts_with('d') && w[1].starts_with('e') && c[1].starts_with("fs"), "{w:?} {c:?}");
        // Or as it sounds everywhere.
        assert_eq!(here(&format!("#set scordatura(notation: sounding)\n{src}")), c);
        // Mozart's viola: E flat major is read in D.
        let s = score("#key(ef, major)\n#part(viola)[ #tuning(preset: half-step-up) ef1 |. ]", &Options::default());
        assert_eq!(s.staves[0].keys[0].fifths(), 2);
        // From the middle of a bar.
        let s = score("#key(d, major)\n#part(double-bass)[ d2 #tuning(preset: solo) d | d1 |. ]", &Options::default());
        let names: Vec<_> = s.staves[0].voices[0].events.iter().map(|e| e.heads[0].written.step).collect();
        assert_eq!((names, s.staves[0].inner_keys.len()), (vec![1, 0, 0], 1));
    }

    #[test]
    fn sounding_pitch_unless_asked() {
        // Bach's fifth suite: the top string is a tone lower.
        let music = "#part(cello)[ #tuning(preset: bach-suite-5) g4 a bf f |. ]";
        assert_eq!(here(music), ["g3", "a3", "bf3", "f3"]);
        assert_eq!(here(&format!("#set scordatura(notation: fingered)\n{music}")), ["a3", "b3", "c4", "f3"]);
        // Never in a concert score.
        let concert = Options { transpose: Some("concert".into()), ..Options::default() };
        assert_eq!(written(&format!("#set scordatura(notation: fingered)\n{music}"), &concert), ["g3", "a3", "bf3", "f3"]);
    }

    #[test]
    fn strings_are_marked_where_they_are_not_implied() {
        let set = "#set scordatura(notation: fingered)\n#part(cello)[ #tuning(preset: bach-suite-5) ";
        // A3 on the D string is written as it sounds, and marked; so is the
        // return to the top string.
        assert_eq!(here(&format!("{set} a'4v2 bf g a ]")), ["a3:II", "c4:I", "a3", "b3"]);
        // A passage on one string says so itself.
        assert_eq!(here(&format!("{set} #sul(d)[ a'4 bf ] r2 ]")), ["a3", "bf3"]);
        let always = format!("#set scordatura(strings: always)\n{set} g4 a f r ]");
        assert_eq!(here(&always), ["a3:I", "b3", "f3:II"]);
    }

    #[test]
    fn tunings_are_announced() {
        let bass = |m: &str| format!("#part(double-bass)[ {m} g1 |. ]");
        assert_eq!(told(&bass("#tuning(preset: solo)")), ["Solo tuning [fs1 b1 e2 a2]"]);
        assert_eq!(told(&format!("#set scordatura(label: text)\n{}", bass("#tuning(preset: solo)"))), ["Solo tuning: F♯ B E A"]);
        assert_eq!(told(&bass("#tuning(preset: viennese)")), ["Viennese tuning [f1 a1 d2 fs2 a2]"]);
        for own in ["c-extension", "five-string", "three-string", "standard"] {
            assert!(told(&bass(&format!("#tuning(preset: {own})"))).is_empty(), "{own}");
        }
        assert_eq!(told(&bass("g1 | #tuning(preset: drop-d) g1 | #tuning(preset: standard)")), ["IV = D", "IV = E"]);
        assert_eq!(told(&bass("#tuning(preset: solo) g1 | #tuning(preset: standard)"))[1], "Standard tuning");
        assert!(told(&format!("#set scordatura(label: none)\n{}", bass("#tuning(preset: solo)"))).is_empty());
    }

    #[test]
    fn strings_set_the_range_and_the_harmonics() {
        assert!(codes("#part(double-bass)[ #tuning(preset: c-extension) c,1 ]").is_empty());
        assert_eq!(codes("#part(double-bass)[ #tuning(preset: c-extension) b,1 ]"), ["W0004"]);
        assert!(codes("#part(double-bass)[ #tuning(preset: five-string) b,1 ]").is_empty());
        assert_eq!(codes("#part(double-bass)[ #tuning(preset: three-string) g,1 ]"), ["W0004"]);
        // G sharp is no harmonic of the usual strings at this place.
        let h = |t: &str| codes(&format!("#part(violin)[ {t} #harmonic(natural)[af''1] ]"));
        assert_eq!(h(""), ["W0028"]);
        assert!(h("#tuning(strings: \"Af3 D4 A4 E5\")").is_empty());
        // The extension, set to a note, is an open string.
        let d = |t: &str| codes(&format!("#part(double-bass)[ {t} #harmonic(natural, note: sounding)[c1] ]"));
        assert!(d("#tuning(preset: c-extension)").is_empty());
    }

    #[test]
    fn mistakes() {
        assert_eq!(engrave("#part(violin)[ #tuning(preset: solo) c1 ]", &Options::default()).unwrap_err()[0].code, "E0201");
        assert_eq!(engrave("#part(violin)[ #tuning(strings: \"G3+C3 D4 A4 E5\") c1 ]", &Options::default()).unwrap_err()[0].code, "E0201");
        assert_eq!(engrave("#part(double-bass)[ #tuning(strings: \"E1+G1 A1 D2 G2\") c1 ]", &Options::default()).unwrap_err()[0].code, "E0201");
        assert_eq!(codes("#part(flute)[ #tuning(preset: solo) c'1 ]"), ["W0006"]);
    }

    #[test]
    fn sul_lines_follow_the_strings() {
        let violin = crate::instruments::lookup("violin").unwrap();
        let t = Tuning::parse("Fs3 D4 A4 E5", 29).unwrap();
        assert_eq!(["fs", "g", "e", "2"].map(|s| string_named(s, violin, Some(&t))), [Some(4), Some(4), Some(1), Some(2)]);
    }

    #[test]
    fn players_with_other_strings_do_not_share_a_staff() {
        let two = |t: &str| score(&format!("#set condense(groups: ((double-bass1, double-bass2),), enabled: true)\n#part(double-bass1)[ {t} g1 ]\n#part(double-bass2)[ g1 ]"), &Options::default()).staves.len();
        assert_eq!(two("#tuning(preset: solo)"), 2);
    }
}

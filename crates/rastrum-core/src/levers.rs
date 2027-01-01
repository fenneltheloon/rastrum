//! Lever harps (Celtic, folk and Irish harps): `#levers(…)`.
//!
//! A lever harp has no pedals. Each string has a lever of its own at the top,
//! which raises that string, and no other octave of it, by a semitone. With
//! the levers down the strings sound the scale the harp is tuned to
//! (`levers.tuning`, E♭ major by default), so a string can play two notes:
//! an E string tuned to E♭ plays E♭ and E♮, never E♯.
//!
//! As with harp pedals, the opening setting is worked out from the music
//! where none is written, and every note is checked against the levers. The
//! difference is that the state is kept string by string.

use std::collections::BTreeMap;

use crate::ast::{LeverSpec, Span};
use crate::codes::*;
use crate::model::{step_letter, Ctx, EvKind, Event, Part, Staff};
use crate::pitch::{Frac, Key, Pitch, FLAT_ORDER};
use crate::style::Style;
use crate::tweak::Tw;

/// The instrument that has levers.
pub(crate) const LEVER_HARP: &str = "lever-harp";

/// The keys a lever harp can be tuned to with every lever down.
/// The flat keys come last again as `bb` and so on.
pub(crate) const TUNINGS: &[&str] = &["c", "f", "bf", "ef", "af", "df", "gf", "cf", "bb", "eb", "ab", "db", "gb", "cb"];

/// A lever setting (all seven letters) or change, at an event.
#[derive(Clone, Debug, Hash, Default, PartialEq)]
pub struct HarpLevers {
    /// Alteration of every string of a letter, by step (C = 0 … B = 6);
    /// `None`: unchanged.
    pub letters: [Option<i8>; 7],
    /// Single strings, over what `letters` says, from the lowest up.
    pub strings: Vec<Pitch>,
    /// `#levers(auto)`: worked out from the music once the part is built.
    pub auto: bool,
    /// Added by Rastrum, not written.
    pub generated: bool,
    /// `names`, `diamonds` or `none`; `None`: the style's choice.
    pub show: Option<String>,
    pub placement: Option<String>,
    pub scope: u32,
    pub span: Span,
    pub tweak: Tw,
}

impl HarpLevers {
    pub(crate) fn new(l: LeverSpec, span: Span, tweak: Tw) -> HarpLevers {
        let mut out = HarpLevers { auto: l.auto, show: l.show, placement: l.placement, scope: l.scope, span, tweak, ..Default::default() };
        for (step, alter, octave) in l.levers {
            match octave {
                None => out.letters[step as usize] = Some(alter),
                Some(o) => out.strings.push(Pitch::new(step, alter, o)),
            }
        }
        out.strings.sort_by_key(|p| p.diatonic());
        out
    }

    /// Add what an earlier `old` at the same moment set and this one does not.
    pub(crate) fn over(&mut self, old: HarpLevers) {
        for p in old.strings {
            if self.letters[p.step as usize].is_none() && !self.strings.iter().any(|q| q.diatonic() == p.diatonic()) {
                self.strings.push(p);
            }
        }
        self.strings.sort_by_key(|p| p.diatonic());
        for (new, old) in self.letters.iter_mut().zip(old.letters) {
            *new = new.or(old);
        }
        self.auto |= old.auto;
        self.tweak = self.tweak.take().or(old.tweak);
    }

    /// Every string is set.
    pub fn full(&self) -> bool {
        self.letters.iter().all(Option::is_some)
    }

    /// How it is printed: `names`, `diamonds` or `none`.
    fn shown<'a>(&'a self, style: &'a Style) -> &'a str {
        match &self.show {
            Some(s) => s,
            None if self.full() => &style.levers.opening,
            None => &style.levers.changes,
        }
    }

    /// The strings drawn as diamonds on the staff. A diamond stands for one
    /// lever, so a change to every string of a letter is written as a name,
    /// and so is a full setting.
    pub fn diamonds(&self, style: &Style) -> &[Pitch] {
        if !self.full() && self.shown(style) == "diamonds" { &self.strings } else { &[] }
    }

    /// What is printed as text: `C♮ D♮ E♭ …` for a setting, `F♯` for every F,
    /// `F♯4` for one string.
    pub fn names(&self, style: &Style) -> String {
        let shown = self.shown(style);
        if shown == "none" {
            return String::new();
        }
        let letters = (0..7u8).filter_map(|s| self.letters[s as usize].map(|a| name(s, a)));
        let strings = self.strings.iter().filter(|_| self.diamonds(style).is_empty()).map(|p| string_name(*p));
        letters.chain(strings).collect::<Vec<_>>().join(" ")
    }
}

fn sign(alter: i8) -> &'static str {
    match alter {
        -2 => "𝄫",
        -1 => "♭",
        0 => "♮",
        1 => "♯",
        _ => "𝄪",
    }
}

fn name(step: u8, alter: i8) -> String {
    format!("{}{}", step_letter(step), sign(alter))
}

fn string_name(p: Pitch) -> String {
    format!("{}{}", name(p.step, p.alter), p.octave)
}

/// Levers spelled like notes, with an octave for a single string:
/// `"c d ef fs g a bf"`, `"fs4 cs5"`. Returns (step, alteration, octave).
pub fn parse_levers(text: &str) -> Result<Vec<(u8, i8, Option<i8>)>, String> {
    let mut out: Vec<(u8, i8, Option<i8>)> = vec![];
    for w in text.split(|c: char| c.is_whitespace() || c == '|' || c == ',').filter(|w| !w.is_empty()) {
        let (note, octave) = match w.find(|c: char| c.is_ascii_digit()) {
            Some(i) => (&w[..i], Some(w[i..].parse::<i8>().ok().filter(|o| *o <= 9).ok_or_else(|| format!("`{w}`: `{}` is not an octave number", &w[i..]))?)),
            None => (w, None),
        };
        let mut cs = note.chars();
        let step = match cs.next().map(|c| c.to_ascii_lowercase()) {
            Some(c @ 'a'..='g') => [5u8, 6, 0, 1, 2, 3, 4][(c as u8 - b'a') as usize],
            _ => return Err(format!("`{w}` is not a string; strings are named like notes")),
        };
        let alter = match cs.as_str() {
            "" => 0,
            acc => crate::pitch::parse_alter(acc).filter(|a| a.abs() <= 1).ok_or_else(|| format!("`{w}`: a string is flat, natural or sharp, not `{acc}`"))?,
        };
        if out.iter().any(|(s, _, o)| *s == step && *o == octave) {
            return Err(format!("the {}{} string is given twice", step_letter(step), octave.map_or(String::new(), |o| o.to_string())));
        }
        out.push((step, alter, octave));
    }
    if out.is_empty() {
        return Err("no strings given".into());
    }
    Ok(out)
}

/// The alteration of each letter's strings with the levers down.
fn open_strings(tuning: &str) -> [i8; 7] {
    let flats = TUNINGS.iter().position(|t| *t == tuning).map_or(3, |i| if i < 8 { i } else { i - 6 });
    let mut open = [0; 7];
    for step in &FLAT_ORDER[..flats] {
        open[*step as usize] = -1;
    }
    open
}

/// The levers as they stand.
#[derive(Clone)]
struct State {
    letters: [i8; 7],
    /// Single strings that differ from their letter, by diatonic number.
    strings: BTreeMap<i32, i8>,
}

impl State {
    fn at(&self, p: Pitch) -> i8 {
        self.strings.get(&p.diatonic()).copied().unwrap_or(self.letters[p.step as usize])
    }
    fn apply(&mut self, l: &HarpLevers) {
        for (step, alter) in l.letters.iter().enumerate() {
            if let Some(a) = alter {
                self.letters[step] = *a;
                self.strings.retain(|d, _| d.rem_euclid(7) as usize != step);
            }
        }
        for p in &l.strings {
            self.strings.insert(p.diatonic(), p.alter);
        }
    }
}

type At = (usize, usize, usize);

fn event(staves: &[Staff], (si, vi, ei): At) -> &Event {
    &staves[si].voices[vi].events[ei]
}

fn event_mut(staves: &mut [Staff], (si, vi, ei): At) -> &mut Event {
    &mut staves[si].voices[vi].events[ei]
}

/// The pitches an event plays, with its grace notes, which come first.
fn played(e: &Event) -> impl Iterator<Item = Pitch> + '_ {
    e.graces.iter().flat_map(|g| &g.heads).chain(&e.heads).map(|h| h.pitch)
}

/// The levers of one part: work out `#levers(auto)` and the opening setting,
/// and check every setting and every note against the levers.
pub(crate) fn harp_levers(cx: &mut Ctx, part: &Part, staves: &mut [Staff], style: &Style) {
    let is_lever = |t: Frac| part.instrument_at(t).id == LEVER_HARP;
    let ever = part.instrument.id == LEVER_HARP || part.changes.iter().any(|c| c.instrument.id == LEVER_HARP);
    let range = part.staves.clone();
    // Every event of the part's own music, in time order.
    let mut own: Vec<At> = vec![];
    for si in range.clone().filter(|&si| staves[si].tab.is_none()) {
        for (vi, v) in staves[si].voices.iter().enumerate().filter(|(_, v)| !v.cue) {
            own.extend((0..v.events.len()).map(|ei| (si, vi, ei)));
        }
    }
    if !ever {
        for &k in &own {
            if let Some(l) = event_mut(staves, k).levers.take() {
                let name = if part.name.is_empty() { part.instrument.name.to_string() } else { part.name.clone() };
                let w = cx.warn(l.span, "`#levers` applies to lever harps").code(W0006).label(format!("{name} is not one"));
                let _ = if part.instrument.id == "harp" {
                    w.help("a concert harp has pedals, `#pedals(…)`; use `#part(lever-harp)` for a harp with levers")
                } else {
                    w
                };
            }
        }
        return;
    }
    own.sort_by_key(|&k| (event(staves, k).time, k));
    let notes: Vec<At> = own.iter().copied().filter(|&k| { let e = event(staves, k); e.kind == EvKind::Note && !e.heads.is_empty() && is_lever(e.time) }).collect();
    let Some(&first) = notes.first() else { return };
    let first_time = event(staves, first).time;
    let open = open_strings(&style.levers.tuning);
    let can = |step: u8, alter: i8| (0..=1).contains(&(alter - open[step as usize]));

    // The opening setting: written at or before the first note, or worked out.
    let opening = |l: &HarpLevers| l.full() || l.auto;
    if !own.iter().any(|&k| { let e = event(staves, k); e.time <= first_time && e.levers.as_ref().is_some_and(opening) }) {
        // On the earliest event of the top staff, where there is one.
        let k = own.iter().copied().find(|k| k.0 == range.start).unwrap_or(own[0]);
        let e = event_mut(staves, k);
        let scope = e.scope;
        e.levers.get_or_insert_with(|| HarpLevers { scope, generated: true, ..Default::default() }).auto = true;
    }

    let marks: Vec<At> = own.iter().copied().filter(|&k| event(staves, k).levers.is_some()).collect();
    for (mi, &k) in marks.iter().enumerate() {
        let (time, mut l) = { let e = event(staves, k); (e.time, e.levers.clone().unwrap()) };
        if !l.auto {
            continue;
        }
        l.auto = false;
        let next = marks[mi + 1..].iter().map(|&n| event(staves, n).time).find(|t| *t > time);
        // The first note of each string up to the next setting or change.
        let mut wanted: BTreeMap<i32, Pitch> = BTreeMap::new();
        for e in notes.iter().map(|&n| event(staves, n)).filter(|e| e.time >= time && next.is_none_or(|t| e.time < t)) {
            for p in played(e).filter(|p| can(p.step, p.alter)) {
                wanted.entry(p.diatonic()).or_insert(p);
            }
        }
        let key = {
            let bars = &staves[k.0].bars;
            bars.iter().rev().find(|b| b.start <= time).or(bars.first()).map_or_else(Key::open, |b| b.key)
        };
        for step in 0..7u8 {
            if l.letters[step as usize].is_some() {
                continue;
            }
            let of_step: Vec<Pitch> = wanted.values().copied().filter(|p| p.step == step).collect();
            let from_key = Some(key.alter_for(step)).filter(|a| can(step, *a)).unwrap_or(open[step as usize]);
            // All alike: the whole letter. Otherwise the letter follows the
            // key, and the strings that differ are named.
            let letter = match of_step.first() {
                Some(p) if of_step.iter().all(|q| q.alter == p.alter) => p.alter,
                _ => from_key,
            };
            l.letters[step as usize] = Some(letter);
            for p in of_step.into_iter().filter(|p| p.alter != letter) {
                if !l.strings.iter().any(|q| q.diatonic() == p.diatonic()) {
                    l.strings.push(p);
                }
            }
        }
        l.strings.sort_by_key(|p| p.diatonic());
        event_mut(staves, k).levers = Some(l);
    }

    if style.levers.check == "off" {
        return;
    }
    let tuned = |step: u8| format!("the {} strings are tuned to {}, and a lever raises them to {}", step_letter(step), name(step, open[step as usize]), name(step, open[step as usize] + 1));
    let retune = |step: u8, alter: i8| {
        TUNINGS.iter().find(|t| (0..=1).contains(&(alter - open_strings(t)[step as usize]))).map(|t| format!("tune the harp another way with `#set levers(tuning: \"{t}\")`, or spell the note on the next string"))
    };
    let mut state = State { letters: open, strings: BTreeMap::new() };
    // The alteration each string was last warned about, until it changes.
    let mut warned: BTreeMap<i32, i8> = BTreeMap::new();
    let mut coming = marks.iter().peekable();
    for &nk in &notes {
        let n = event(staves, nk);
        while let Some(&&mk) = coming.peek().filter(|&&&mk| event(staves, mk).time <= n.time) {
            coming.next();
            let l = event(staves, mk).levers.as_ref().unwrap();
            let set = (0..7u8).filter_map(|s| l.letters[s as usize].map(|a| (s, a))).chain(l.strings.iter().map(|p| (p.step, p.alter)));
            for (step, alter) in set.filter(|(s, a)| !l.generated && !can(*s, *a)) {
                let w = cx.warn(l.span, format!("no lever gives {}", name(step, alter))).code(W0026).label(tuned(step));
                if let Some(h) = retune(step, alter) {
                    let _ = w.help(h);
                }
            }
            state.apply(l);
            warned.retain(|d, _| l.letters[d.rem_euclid(7) as usize].is_none() && !l.strings.iter().any(|p| p.diatonic() == *d));
        }
        if n.tie_in {
            continue;
        }
        for p in played(n) {
            let now = state.at(p);
            if now == p.alter || warned.insert(p.diatonic(), p.alter) == Some(p.alter) {
                continue;
            }
            if !can(p.step, p.alter) {
                let w = cx.warn(n.span, format!("no lever gives {}", name(p.step, p.alter))).code(W0026).label(tuned(p.step));
                if let Some(h) = retune(p.step, p.alter) {
                    let _ = w.help(h);
                }
                continue;
            }
            let way = if p.alter > open[p.step as usize] { "up" } else { "down" };
            let write = match p.alter { -1 => "b", 1 => "#", _ => "n" };
            let mut w = cx
                .warn(n.span, format!("{} needs its lever {way}", string_name(p)))
                .code(W0026)
                .label(format!("this string is {} here", name(p.step, now)))
                .help(format!("change it before this note: `#levers(\"{}{write}{}\")`", step_letter(p.step).to_ascii_lowercase(), p.octave));
            // The same sound on a neighbouring string, as the levers stand.
            let beside = [-1, 1].into_iter().map(|d| Pitch::from_diatonic(p.diatonic() + d, 0)).map(|q| Pitch { alter: state.at(q), ..q }).find(|q| q.semitones() == p.semitones());
            if let Some(q) = beside {
                w = w.note(format!("or write {}, which the levers already play", string_name(q)));
            }
            let _ = w;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(src: &str) -> (crate::model::Built, Vec<crate::Diagnostic>) {
        let (ast, mut diags, sources) = crate::parser::parse(src);
        let score = crate::model::build(&sources, &ast, &crate::Options::default(), &Style::default(), &mut diags);
        (score, diags)
    }

    fn settings(src: &str) -> (Vec<String>, Vec<&'static str>) {
        let (score, diags) = read(src);
        let style = Style::default();
        let events = score.staves.iter().flat_map(|s| &s.voices).flat_map(|v| &v.events);
        let shown = events.filter_map(|e| e.levers.as_ref()).map(|l| format!("{} / {}", l.names(&style), l.diamonds(&style).iter().map(|p| string_name(*p)).collect::<Vec<_>>().join(" ")));
        (shown.collect(), diags.iter().map(|d| d.code).collect())
    }

    #[test]
    fn spelling() {
        assert_eq!(parse_levers("fs4, Bb C"), Ok(vec![(3, 1, Some(4)), (6, -1, None), (0, 0, None)]));
        for bad in ["", "h", "fss", "fsn", "f f", "fs4 fn4", "f44"] {
            assert!(parse_levers(bad).is_err(), "{bad}");
        }
        // One string and its whole letter are not the same.
        assert!(parse_levers("f fs4").is_ok());
    }

    #[test]
    fn opening_from_the_key_and_the_music() {
        // The harp is tuned to E♭ major: the key asks for F♯, the music for one B♭.
        let (s, d) = settings("#key(g, major)\n#part(lever-harp)[ #staff[ g'4 bf f a ] #staff[ b,1 ] ]");
        assert_eq!(s, ["C♮ D♮ E♮ F♯ G♮ A♮ B♮ B♭5 / "]);
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn a_lever_moves_one_string() {
        let music = |change: &str| settings(&format!("#part(lever-harp)[ #levers(\"c d e f g a b\") f'4 a c f | #levers(\"{change}\") fs,4 a c fs ]"));
        // The other octave's F is still natural.
        assert_eq!(music("fs5"), (vec!["C♮ D♮ E♮ F♮ G♮ A♮ B♮ / ".into(), " / F♯5".into()], vec![W0026]));
        assert_eq!(music("fs5 fs6"), (vec!["C♮ D♮ E♮ F♮ G♮ A♮ B♮ / ".into(), " / F♯5 F♯6".into()], vec![]));
        // Every F: a name.
        assert_eq!(music("fs").0[1], "F♯ / ");
        assert!(music("fs").1.is_empty());
    }

    #[test]
    fn levers_only_raise() {
        // Tuned to E♭ major, D is natural or sharp, and E flat or natural.
        // Engraved, so that the `#set` rules are read.
        let codes = |src: &str| crate::engrave(src, &crate::Options::default()).unwrap().diagnostics.iter().map(|d| d.code).collect::<Vec<_>>();
        assert_eq!(codes("#part(lever-harp)[ df'1 ]"), [W0026]);
        assert!(codes("#set levers(tuning: \"af\")\n#part(lever-harp)[ df'1 ]").is_empty());
        assert_eq!(codes("#part(lever-harp)[ #levers(\"c d es f g a b\") c'1 ]"), [W0026]);
        assert!(codes("#set levers(check: off)\n#part(lever-harp)[ df'1 ]").is_empty());
    }

    #[test]
    fn levers_and_pedals_belong_to_their_own_harps() {
        assert_eq!(settings("#part(harp)[ #levers(\"fs4\") c'1 ]"), (vec![], vec![W0006]));
        assert_eq!(settings("#part(lever-harp)[ #pedals(\"fs\") c'1 ]").1, [W0006]);
    }

    #[test]
    fn a_note_over_a_barline_has_its_setting_once() {
        assert_eq!(settings("#meter(2/4)\n#part(lever-harp)[ #levers(auto) c'1 ]").0.len(), 1);
        let (s, _) = read("#meter(2/4)\n#part(harp)[ #pedals(auto) c'1 ]");
        assert_eq!(s.staves.iter().flat_map(|s| &s.voices).flat_map(|v| &v.events).filter(|e| e.harp_pedals.is_some()).count(), 1);
    }

    #[test]
    fn diamonds_sit_on_their_string_before_the_note() {
        let src = "#part(lever-harp)[ #levers(\"c d e f g a b\") c'4 d r #levers(\"fs4 gs4 a4 b4\") g ]";
        let (score, _) = read(src);
        let e = score.staves[0].voices[0].events.iter().filter_map(|e| e.levers.as_ref()).nth(1).unwrap();
        assert_eq!(e.strings, [Pitch::new(3, 1, 4), Pitch::new(4, 1, 4), Pitch::new(5, 0, 4), Pitch::new(6, 0, 4)]);
        let width = |src: &str| crate::engrave(src, &crate::Options::default()).unwrap().systems.iter().map(|s| s.width).fold(0.0, f64::max);
        // They take room of their own.
        assert!(width(src) > width(&src.replace("#levers(\"fs4 gs4 a4 b4\")", "")) + 1.0);
    }

    #[test]
    fn every_salzedo_sign_is_in_the_command_table() {
        let (c, _) = crate::commands::lookup("salzedo").unwrap();
        let listed: Vec<&str> = c.param("sign").unwrap().values.split(" | ").collect();
        let mut signs: Vec<&str> = crate::salzedo::HARP_SIGNS.iter().map(|s| s.name).collect();
        assert_eq!(signs.len(), 26);
        signs.sort_by_key(|n| listed.iter().position(|l| l == n));
        assert_eq!(listed, signs);
        for n in signs {
            let (score, d) = read(&format!("#part(harp)[ c'1 #salzedo({n}) ]"));
            assert!(d.is_empty(), "{n}: {d:?}");
            assert_eq!(score.staves[0].voices[0].events[0].arts.len(), 1);
        }
        let (_, d) = read("#part(harp)[ c'1 #salzedo(thundr) ]");
        assert!(d[0].is_error());
    }
}

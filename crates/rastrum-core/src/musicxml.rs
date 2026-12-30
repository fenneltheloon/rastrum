//! MusicXML: a score as notation programs exchange it. [`import`] reads a
//! file as Rastrum source, [`export`] writes a score.
//!
//! [`export`] writes MusicXML 4.0 (`score-partwise`) from the evaluated
//! score, the same one the layout engraves, so what a part shows is what the
//! engraving shows: transposed or at concert pitch, with its cues, divided
//! staves and ossias. The layout's decisions that mean something without a
//! page (beams, stem directions, rests left out) come from the layout itself
//! (see `crate::layout::notated`); positions, spacing and system breaks
//! that were not written are left to the program that reads the file.
//!
//! A MusicXML file holds one movement, so a work with movements gives one
//! file for each.
//!
//! - `part`: the measures of a part and what goes between its notes.
//! - `directions`: dynamics, texts, lines, harp pedals, drawbars.
//! - `note`: notes and rests with their notations and lyrics.
//! - `harmony`, `analysis`, `sounds`, `repeats`, `spans`, `text`: chord
//!   symbols, Roman numerals and figured bass, instrument sounds, bar repeats written out, the numbers of overlapping
//!   spans, and markup as words.

mod analysis;
mod directions;
mod harmony;
mod import;
mod note;
pub(crate) mod part;
pub(crate) mod repeats;
pub(crate) mod sounds;
mod spans;
pub(crate) mod text;
mod xml;

pub use import::import;

use serde::Serialize;

use crate::ast::Document;
use crate::diagnostic::Diagnostic;
use crate::layout::Notated;
use crate::model::Score;
use crate::render::PageOut;
use crate::source::{Loader, Sources};
use crate::style::Style;
use crate::Options;
use part::{decimal, PartWriter};
use repeats::Repeated;
use xml::Xml;

/// The height of a staff in tenths, the unit MusicXML measures in.
const STAFF_TENTHS: f64 = 40.0;

/// Typst markup as the plain text it prints, for the tests of other modules.
#[cfg(test)]
pub(crate) fn plain_text(markup: &str) -> String {
    text::plain(markup, true)
}

/// A project as MusicXML.
#[derive(Clone, Debug, Default, Serialize)]
pub struct MusicXml {
    /// One file for each movement in which music is played; a single one for
    /// a work without movements, and none for a score without music.
    pub files: Vec<MusicXmlFile>,
    pub diagnostics: Vec<Diagnostic>,
}

/// One MusicXML file.
#[derive(Clone, Debug, Serialize)]
pub struct MusicXmlFile {
    /// The movement's number from 1, its label and its title. All empty in a
    /// work without movements.
    pub movement: Option<usize>,
    pub handle: Option<String>,
    pub title: Option<String>,
    /// The document, `<?xml …` and all.
    pub xml: String,
}

impl MusicXmlFile {
    /// What to add to the name of a work's file for this movement:
    /// `-1-allegro`. Empty in a work without movements.
    pub fn suffix(&self) -> String {
        movement_suffix(self.movement, self.handle.as_deref(), self.title.as_deref())
    }
}

/// What to add to the name of a work's file for a movement: `-1-allegro`.
pub(crate) fn movement_suffix(movement: Option<usize>, handle: Option<&str>, title: Option<&str>) -> String {
    let Some(n) = movement else { return String::new() };
    let mut slug = String::new();
    for c in handle.or(title).unwrap_or("").chars() {
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    format!("-{n}-{slug}").trim_end_matches('-').to_string()
}

/// What the writers of the parts share.
struct Exported<'a> {
    score: &'a Score,
    style: &'a Style,
    opts: &'a Options,
    notated: Notated,
    repeated: Vec<Repeated>,
    /// The parts written, by their place in the score: players who are
    /// tacet have no staff.
    parts: Vec<usize>,
}

impl Exported<'_> {
    /// Which of the measures without a number of their own `mi` is, from 1.
    fn uncounted(&self, mi: usize) -> usize {
        self.score.measures[..=mi].iter().enumerate().filter(|(i, m)| m.split_start || m.pickup && *i > 0).count()
    }
}

/// Write a project as MusicXML. The options choose the score or a part score
/// (`part`, `template`), the parts and the movements, as for
/// [`crate::engrave_project`]. Players always have a part of their own:
/// condensing is for the page.
pub fn export(src: &str, loader: Loader, opts: &Options) -> Result<MusicXml, Vec<Diagnostic>> {
    crate::glyphs::with_font(crate::music_font(opts), || export_in_font(src, loader, opts))
}

fn export_in_font(src: &str, loader: Loader, opts: &Options) -> Result<MusicXml, Vec<Diagnostic>> {
    let parsed = crate::parse(src, loader);
    let (doc, sources, mut diags) = (&parsed.doc, &parsed.sources, parsed.diags.clone());
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    let mut opts = opts.with_template(doc);
    let style = opts.style.as_object().cloned().unwrap_or_default();
    opts.style = serde_json::Value::Object(style.into_iter().chain([("condense.enabled".to_string(), false.into())]).collect());
    if opts.template.as_deref() != Some("blank") {
        crate::check_no_music(doc, sources, &mut diags);
    }
    let files = if doc.movements.is_empty() { single(doc, sources, &opts, &mut diags) } else { movements(doc, sources, &opts, &mut diags) };
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    Ok(MusicXml { files, diagnostics: diags })
}

fn single(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Vec<MusicXmlFile> {
    crate::check_outputs(doc, sources, diags);
    let Some((doc, opts)) = crate::for_output(doc, sources, opts, diags) else { return vec![] };
    let style = crate::resolve_style(&doc, sources, &opts, diags);
    crate::check_music_font(&doc, &style, sources, &opts, diags);
    let score = crate::model::build(sources, &doc, &opts, &style, diags);
    if diags.iter().any(|d| d.is_error()) {
        return vec![];
    }
    if score.parts.iter().all(|p| p.tacet) {
        return vec![];
    }
    vec![MusicXmlFile { movement: None, handle: None, title: None, xml: write(&score, &style, &opts, None) }]
}

fn movements(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Vec<MusicXmlFile> {
    let built = crate::work::engravings(doc, sources, opts, diags);
    if diags.iter().any(|d| d.is_error()) {
        return vec![];
    }
    built
        .into_iter()
        .filter(|(_, score, ..)| score.parts.iter().any(|p| !p.tacet))
        .map(|(n, score, style, opts)| {
            let m = &doc.movements[n - 1];
            let title = m.title.clone();
            let xml = write(&score, &style, &opts, Some((n, title.as_deref())));
            MusicXmlFile { movement: Some(n), handle: m.handle.as_ref().map(|h| h.0.clone()), title, xml }
        })
        .collect()
}

fn write(score: &Score, style: &Style, opts: &Options, movement: Option<(usize, Option<&str>)>) -> String {
    let (score, repeated) = repeats::write_out(score);
    let page = crate::page_for(style, opts, score.staves.len());
    let notated = crate::layout::notated(&score, style, &page, opts);
    let parts = (0..score.parts.len()).filter(|&i| !score.parts[i].tacet).collect();
    let ex = Exported { score: &score, style, opts, notated, repeated, parts };
    let mut next_channel = 1;
    let writers: Vec<PartWriter> = ex.parts.iter().map(|&pi| PartWriter::new(&ex, pi, &mut next_channel)).collect();

    let mut x = Xml::default();
    x.text.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n");
    x.open("score-partwise", &[("version", "4.0")]);
    header(&mut x, &ex, movement);
    defaults(&mut x, &ex, &page);
    credits(&mut x, &ex, &page);
    part_list(&mut x, &ex, &writers);
    for w in writers {
        w.write(&mut x);
    }
    x.close();
    x.text
}

/// Titles and who made the music.
fn header(x: &mut Xml, ex: &Exported, movement: Option<(usize, Option<&str>)>) {
    let get = |k: &str| ex.score.header(k).map(|t| text::plain(t, true)).filter(|v| !v.is_empty());
    let (title, opus) = (get("title"), get("opus"));
    if title.is_some() || opus.is_some() {
        x.open("work", &[]);
        if let Some(o) = &opus {
            x.leaf("work-number", &[], o);
        }
        if let Some(t) = &title {
            x.leaf("work-title", &[], t);
        }
        x.close();
    }
    if let Some((n, title)) = movement {
        x.number("movement-number", n as i64);
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            x.leaf("movement-title", &[], &text::plain(t, true));
        }
    } else if let Some(p) = get("piece") {
        x.leaf("movement-title", &[], &p);
    }
    x.open("identification", &[]);
    for (key, kind) in [("composer", "composer"), ("lyricist", "lyricist"), ("poet", "poet"), ("arranger", "arranger")] {
        if let Some(v) = get(key) {
            x.leaf("creator", &[("type", kind)], &v);
        }
    }
    if let Some(v) = get("copyright") {
        x.leaf("rights", &[], &v);
    }
    x.open("encoding", &[]);
    x.leaf("software", &[], &format!("Rastrum {}", env!("CARGO_PKG_VERSION")));
    for element in ["accidental", "beam", "stem"] {
        x.empty("supports", &[("element", element), ("type", "yes")]);
    }
    let breaks = ex.score.measures.iter().any(|m| m.break_after);
    x.empty("supports", &[("element", "print"), ("attribute", "new-system"), ("type", "yes"), ("value", if breaks { "yes" } else { "no" })]);
    x.close();
    if let Some(v) = get("source") {
        x.leaf("source", &[], &v);
    }
    // Fields named `dedication` or `date` stop music21 (10.x) from reading.
    let rest = [("subtitle", "subtitle"), ("dedication", "dedicated to"), ("instrument", "instrument"), ("date", "date written"), ("tagline", "tagline")].map(|(k, name)| (name, get(k)));
    if rest.iter().any(|r| r.1.is_some()) {
        x.open("miscellaneous", &[]);
        for (k, v) in &rest {
            if let Some(v) = v {
                x.leaf("miscellaneous-field", &[("name", k)], v);
            }
        }
        x.close();
    }
    x.close();
}

/// The size of the staff and the page, and the fonts.
fn defaults(x: &mut Xml, ex: &Exported, page: &PageOut) {
    x.open("defaults", &[]);
    x.open("scaling", &[]);
    x.leaf("millimeters", &[], &decimal(page.staff_space_mm * 4.0));
    x.leaf("tenths", &[], &decimal(STAFF_TENTHS));
    x.close();
    if ex.score.concert {
        x.empty("concert-score", &[]);
    }
    let tenths = |mm: f64| decimal(part::tenths(mm / page.staff_space_mm));
    if let (Some(w), Some(h)) = (page.width_mm, page.height_mm) {
        x.open("page-layout", &[]);
        x.leaf("page-height", &[], &tenths(h));
        x.leaf("page-width", &[], &tenths(w));
        x.open("page-margins", &[("type", "both")]);
        x.leaf("left-margin", &[], &tenths(page.margin_left_mm + page.gutter_mm));
        x.leaf("right-margin", &[], &tenths(page.margin_right_mm));
        x.leaf("top-margin", &[], &tenths(page.margin_top_mm));
        x.leaf("bottom-margin", &[], &tenths(page.margin_bottom_mm));
        x.close();
        x.close();
    }
    let ts = &ex.style.text;
    // Text sizes are in staff spaces; fonts are measured in points.
    let points = |spaces: f64| decimal(spaces * page.staff_space_mm * 72.0 / 25.4);
    x.empty("music-font", &[("font-family", &ex.style.music.font), ("font-size", &points(4.0))]);
    x.empty("word-font", &[("font-family", &ts.font), ("font-size", &points(ts.expression_size))]);
    let lyrics = if ts.lyric_font.is_empty() { &ts.font } else { &ts.lyric_font };
    x.empty("lyric-font", &[("font-family", lyrics), ("font-size", &points(ts.lyric_size))]);
    x.close();
}

/// The titles as they stand on the first page, which only makes sense on a
/// page of a known size.
fn credits(x: &mut Xml, ex: &Exported, page: &PageOut) {
    let (Some(w), Some(h)) = (page.width_mm, page.height_mm) else { return };
    let ts = &ex.style.text;
    let tenths = |mm: f64| part::tenths(mm / page.staff_space_mm);
    let line = |points: f64| tenths(points * 1.3 * 25.4 / 72.0);
    let (left, right) = (tenths(page.margin_left_mm + page.gutter_mm), tenths(w - page.margin_right_mm));
    let mut y = tenths(h - page.margin_top_mm);
    let mut credit = |key: &str, kind: &str, size: f64, bold: bool, justify: &str, at: f64, y: f64| {
        let text = ex.score.header(key).map(|t| text::plain(t, true)).unwrap_or_default();
        if text.trim().is_empty() {
            return false;
        }
        x.open("credit", &[("page", "1")]);
        // Some programs stop at a type they do not know.
        if !kind.is_empty() {
            x.leaf("credit-type", &[], kind);
        }
        let (at, y, size) = (decimal(at), decimal(y), decimal(size));
        let mut attrs = vec![("default-x", at.as_str()), ("default-y", y.as_str()), ("justify", justify), ("valign", "top"), ("font-size", size.as_str())];
        if bold {
            attrs.push(("font-weight", "bold"));
        }
        x.leaf("credit-words", &attrs, text.trim());
        x.close();
        true
    };
    let middle = (left + right) / 2.0;
    for (key, kind, size, bold) in [("dedication", "", ts.header_size, false), ("title", "title", ts.title_size, true), ("subtitle", "subtitle", ts.subtitle_size, false)] {
        if credit(key, kind, size, bold, "center", middle, y) {
            y -= line(size);
        }
    }
    let (mut l, mut r) = (y, y);
    for (key, kind) in [("lyricist", "lyricist"), ("poet", "lyricist"), ("instrument", "part name")] {
        if credit(key, kind, ts.header_size, false, "left", left, l) {
            l -= line(ts.header_size);
        }
    }
    for (key, kind) in [("composer", "composer"), ("arranger", "arranger"), ("opus", "")] {
        if credit(key, kind, ts.header_size, false, "right", right, r) {
            r -= line(ts.header_size);
        }
    }
    credit("copyright", "rights", ts.header_size, false, "center", middle, tenths(page.margin_bottom_mm));
}

/// The parts, the brackets that join them and the instruments they play.
fn part_list(x: &mut Xml, ex: &Exported, writers: &[PartWriter]) {
    let connect = ex.style.barlines.connect.as_str();
    x.open("part-list", &[]);
    // An organ's pedal staff has its own barlines unless a group joins them.
    let all = connect == "all" && (writers.len() > 1 || ex.parts.iter().any(|&p| !ex.notated.organ_braces[p].is_empty()));
    if all {
        x.open("part-group", &[("type", "start"), ("number", "1")]);
        x.leaf("group-symbol", &[], "none");
        x.leaf("group-barline", &[], "yes");
        x.close();
    }
    let shown = |b: &&(usize, usize)| ex.parts.iter().filter(|p| (b.0..=b.1).contains(*p)).count() > 1;
    let brackets: Vec<_> = ex.notated.brackets.iter().filter(shown).collect();
    for w in writers {
        if brackets.iter().any(|b| ex.parts.iter().find(|p| **p >= b.0) == Some(&w.pi)) {
            x.open("part-group", &[("type", "start"), ("number", "2")]);
            x.leaf("group-symbol", &[], "bracket");
            x.leaf("group-barline", &[], if matches!(connect, "groups" | "all") { "yes" } else { "no" });
            x.close();
        }
        x.open("score-part", &[("id", &format!("P{}", w.pi + 1))]);
        x.leaf("part-name", &[], &w.part.name);
        if !w.part.short.is_empty() {
            x.leaf("part-abbreviation", &[], &w.part.short);
        }
        for p in &w.played {
            x.open("score-instrument", &[("id", &p.id)]);
            x.leaf("instrument-name", &[], &p.name);
            if !p.short.is_empty() {
                x.leaf("instrument-abbreviation", &[], &p.short);
            }
            if let Some(s) = p.sound {
                x.leaf("instrument-sound", &[], s.id);
            }
            x.close();
        }
        for p in &w.played {
            x.open("midi-instrument", &[("id", &p.id)]);
            x.number("midi-channel", p.channel as i64);
            x.number("midi-program", p.sound.map_or(1, |s| s.program) as i64);
            if let Some(k) = p.sound.and_then(|s| s.key) {
                // Counted from 1, as MIDI's keys from 0.
                x.number("midi-unpitched", k as i64 + 1);
            }
            x.close();
        }
        x.close();
        if brackets.iter().any(|b| ex.parts.iter().rev().find(|p| **p <= b.1) == Some(&w.pi)) {
            x.empty("part-group", &[("type", "stop"), ("number", "2")]);
        }
    }
    if all {
        x.empty("part-group", &[("type", "stop"), ("number", "1")]);
    }
    x.close();
}

#[cfg(test)]
mod tests;

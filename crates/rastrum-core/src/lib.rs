//! Rastrum: a music markup language and engraving engine.
//!
//! The pipeline is `parse` → `model::build` (semantic score) → `layout::engrave`
//! (spacing, line breaking, drawing) → [`Output`] (one SVG per system plus text
//! overlays that the host, usually Typst, places using its own fonts). The
//! phases are memoized so that recompiling after an edit is fast: see
//! [`incremental`].
//!
//! Projects can span several files (`#include "path"`); pass a loader to
//! [`engrave_project`]. All engraving settings live in [`style::Style`], which
//! the score's set rules and [`Options::style`] override.

mod accidentals;
pub mod analysis;
pub mod ast;
pub mod chord_symbols;
pub mod figured_bass;
pub mod numerals;
pub mod codes;
mod clefs;
pub mod color;
pub mod commands;
pub mod diagnostic;
pub mod embed;
pub mod diagrams;
mod extension;
pub mod fingering;
pub mod fretted;
pub mod glyphs;
pub(crate) mod harmonics;
pub mod incremental;
pub mod instruments;
pub mod layout;
pub mod levers;
pub mod measure;
pub mod midi;
pub mod model;
pub mod musicxml;
pub mod named_layout;
pub mod noteheads;
pub mod parser;
pub mod pitch;
pub mod render;
pub mod salzedo;
pub mod source;
pub mod rules;
pub mod style;
pub mod tweak;
pub mod usage;

mod condense;
pub(crate) mod scordatura;
mod cues;
mod divisi;
mod draft;
mod doubling;
mod ossia;
pub mod work;
pub mod write;

use serde::Deserialize;

pub use render::{system_id, Drawn, MovementOut, Output, PageOut, SourceLink, Spread, SystemOut, TextItem};
pub use diagnostic::{Diagnostic, Severity};
pub use glyphs::MusicFont;
pub use source::{Loader, Sources};
pub use style::Style;

/// Engraving options from the host. Everything about how the music looks is
/// in `style`; these are the things only the host knows.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Options {
    /// Width available for each system, in staff spaces. `None`: derive it from
    /// the style's page size, margins and staff space.
    pub width: Option<f64>,
    /// Width available for each system in millimetres (used when `width` is
    /// not given). Hosts that know their text width but let the style choose
    /// the staff size pass this.
    pub line_width_mm: Option<f64>,
    /// Override the score's `transpose` setting: "written" or "concert".
    pub transpose: Option<String>,
    /// Render only these parts (by label, index, instrument id or name), as a
    /// smaller full score.
    pub parts: Option<Vec<String>>,
    /// Set for a project's layout (see [`named_layout`]): `parts` are labels
    /// only, and with the parts template they are the players of one part score.
    #[serde(skip)]
    pub parts_by_label: bool,
    /// Header fields, over the score's own, in plain text.
    #[serde(skip)]
    pub info: std::collections::BTreeMap<String, String>,
    /// Engrave the part score of the part with this label: the score's
    /// `#set part(…)` settings apply, and its cues are drawn.
    pub part: Option<String>,
    /// `"parts"`: engrave the whole input with the part-score template (written
    /// pitch, uncondensed, multi-bar rests, `#set part(…)` settings and cues),
    /// as for a file that holds or includes the parts a few players share.
    /// `None` or `"score"`: the score template, unless `part` is set.
    pub template: Option<String>,
    /// Embed text as `<text>` elements in the SVG (for standalone SVG use).
    pub embed_text: bool,
    /// The host has a text font of its own, a document's: `text.font` and
    /// `text.tab-font` are empty unless the score or `style` sets them.
    pub document_fonts: bool,
    /// Style overrides, applied over the score's own set rules.
    /// Nested (`{"beams": {"thickness": 0.6}}`) or dotted (`{"beams.thickness": 0.6}`).
    pub style: serde_json::Value,
    /// In a work with movements, engrave only these, by handle (`adagio`) or
    /// number from 1 (`"2"`).
    pub movements: Option<Vec<String>>,
    /// Set by the engraver for each movement: the number of its first bar,
    /// less one, when bar numbers run on through the work.
    #[serde(skip)]
    pub first_bar: i32,
    /// Set by the engraver: automatic rehearsal marks already used.
    #[serde(skip)]
    pub first_mark: usize,
    /// Set by the engraver: parts hidden by `#show @label: none` in this
    /// output. They are read, for cues, but get no staff.
    #[serde(skip)]
    pub hidden: Vec<String>,
    /// Set by the engraver: parts that are tacet in this movement and are
    /// shown on its first system only.
    #[serde(skip)]
    pub tacet_staves: Vec<String>,
    /// The music font to draw with: the key of a font loaded with
    /// [`glyphs::load`]. `None`: Bravura. Hosts find the font the score asks
    /// for with [`music_font_request`], load it, and set this.
    #[serde(skip)]
    pub music_font: Option<String>,
    /// Read note names the old way, before pitches followed the key (a note
    /// without an accidental is natural; `n` forces a natural sign), and
    /// report each note's key-relative spelling as a `W0015` suggestion.
    /// Used by `rastrum migrate`.
    #[serde(skip)]
    pub legacy_pitch: bool,
    /// Place the first note of every staff the old way, from the instrument's
    /// own clef whatever `#clef` the staff starts with, and report the octave
    /// marks that it needs now as a `W0029` suggestion. Used by
    /// `rastrum migrate`.
    #[serde(skip)]
    pub legacy_octaves: bool,
    /// Where to divide bars too wide for a system (from a first layout's
    /// [`Output::long_bars`]): system breaks inside those bars.
    #[serde(skip)]
    pub split_bars: Vec<pitch::Frac>,
    /// The widths and heights of texts as the host typesets them, in staff
    /// spaces, by the keys of [`measure::text_requests`]. Texts without one
    /// are laid out by an estimate.
    pub text_extents: std::collections::BTreeMap<String, measure::Extent>,
}

impl Options {
    /// True when engraving a part score: one player's (`part`), or the whole
    /// input with the parts template (`template: "parts"`).
    pub fn is_part_score(&self) -> bool {
        self.part.is_some() || self.template.as_deref() == Some("parts")
    }

    /// True when engraving with the lead-sheet template (and not a part score).
    pub fn is_lead_sheet(&self) -> bool {
        self.part.is_none() && self.template.as_deref() == Some("lead-sheet")
    }

    /// `layout.template` in the host's style overrides, dotted or nested.
    fn style_template(&self) -> Option<String> {
        let o = self.style.as_object()?;
        o.get("layout.template").or_else(|| o.get("layout").and_then(|l| l.get("template"))).and_then(|v| v.as_str()).map(str::to_string)
    }

    /// As [`with_template`](Self::with_template), to read or check the music
    /// without engraving it: the parts that a lead sheet leaves out are read too.
    pub(crate) fn for_reading(&self, doc: &ast::Document) -> Options {
        Options { parts: self.parts.clone(), parts_by_label: self.parts_by_label, ..self.with_template(doc) }
    }

    /// The labels in `layout.melody`: the host's style wins, then `#set
    /// lead-sheet(…)`, then the top of the main file.
    fn melody(&self, doc: &ast::Document) -> Option<Vec<String>> {
        let host = self.style.as_object().map(style::flatten).into_iter().flatten().filter(|(k, _)| k == "layout.melody" || k == "layout.layout.melody").map(|(_, v)| v).last();
        let sheet = doc.outputs.iter().filter(|b| b.target == ast::OutputTarget::LeadSheet).flat_map(|b| &b.style);
        let value = host.or_else(|| doc.style.iter().chain(sheet).filter(|e| e.key == "layout.melody").last().map(|e| e.value.clone()))?;
        style::labels_in(&value)
    }

    /// These options with the template filled in from the score: the host's
    /// `part` or `template` win, then `layout.template` in the host's style,
    /// then `#set layout(template: …)` at the top of the main file.
    pub fn with_template(&self, doc: &ast::Document) -> Options {
        let mut o = self.clone();
        if o.part.is_none() && o.template.is_none() {
            o.template = o.style_template().or_else(|| doc.style.iter().rev().find(|e| e.key == "layout.template").and_then(|e| e.value.as_str()).map(str::to_string));
        }
        if o.template.as_deref() == Some("score") {
            o.template = None;
        }
        // A lead sheet shows the melody alone.
        if o.is_lead_sheet() && o.parts.is_none() {
            if let Some(melody) = o.melody(doc) {
                (o.parts, o.parts_by_label) = (Some(melody), true);
            }
        }
        o
    }
}

/// What the blank template changes, over the file's own settings.
const BLANK_STYLE: &[(&str, &str)] = &[
    ("layout.bars-per-system", "1"),
    ("spacing.justify", "all"),
    ("bar-numbers.show", "none"),
    ("rests.multi-rests", "off"),
    ("condense.enabled", "false"),
    ("staves.hide-empty", "false"),
];

/// The blank template: the parts' staves with their clefs, keys and meters,
/// and no music: a first system and a second, which the host repeats to fill
/// the page (`layout.blank-pages`, `layout.blank-systems`). A file without
/// parts gets one plain staff.
fn blank_staves(d: &mut ast::Document) {
    use ast::{Command, Item};
    let setup = |i: &Item| matches!(i, Item::Cmd { cmd: Command::Key { .. } | Command::KeyNone | Command::Time(_) | Command::Clef(_), .. });
    d.globals.retain(|i| setup(i) || matches!(i, Item::Cmd { cmd: Command::Transpose(_), .. }));
    let time = d.globals.iter().chain(d.parts.iter().flat_map(|p| p.staves.iter().flat_map(|s| s.voices.iter().flatten()))).find_map(|i| match i {
        Item::Cmd { cmd: Command::Time(t), .. } => Some(t.clone()),
        _ => None,
    });
    let (num, den) = match time {
        Some(ast::TimeSpec::Fraction(n, d)) => (n, d),
        Some(ast::TimeSpec::Additive(v, d)) => (v.iter().sum(), d),
        Some(ast::TimeSpec::Cut) => (2, 2),
        _ => (4, 4),
    };
    let bar = Item::Skip { dur: ast::Duration::denominator_to_log(den).map(|log| ast::Duration { log, dots: 0 }), count: num.max(1), span: ast::Span::default() };
    let music = |lead: Vec<Item>| {
        let mut v = lead;
        let brk = Item::Cmd { cmd: Command::Break, span: ast::Span::default() };
        // The third system only keeps the end barline off the second.
        v.extend([bar.clone(), brk.clone(), bar.clone(), brk, bar.clone()]);
        v
    };
    d.global_music.clear();
    d.system_chords.clear();
    d.system_numerals.clear();
    d.system_figures.clear();
    d.parts.retain(|p| p.has_music());
    if d.parts.is_empty() {
        let (doc, _, _) = parser::parse("#part(staff, instrument: voice, name: \"\")[ s1 ]");
        d.parts = doc.parts;
    }
    for p in &mut d.parts {
        for st in &mut p.staves {
            st.lyrics.clear();
            st.voices.truncate(1);
            for v in &mut st.voices {
                let lead: Vec<Item> = v.iter().take_while(|i| matches!(i, Item::Cmd { .. })).filter(|i| setup(i)).cloned().collect();
                *v = music(lead);
            }
        }
    }
    d.style.extend(BLANK_STYLE.iter().map(|(k, v)| ast::StyleEntry { key: k.to_string(), value: serde_json::Value::String(v.to_string()), span: ast::Span::default() }));
}

/// What the lead-sheet template changes, under the file's own settings.
const LEAD_SHEET_STYLE: &[(&str, &str)] = &[("layout.bars-per-system", "4"), ("names.show", "none")];

impl Default for Options {
    fn default() -> Self {
        Options {
            width: None,
            line_width_mm: None,
            transpose: None,
            parts: None,
            parts_by_label: false,
            info: Default::default(),
            part: None,
            template: None,
            embed_text: false,
            document_fonts: false,
            style: serde_json::Value::Null,
            movements: None,
            first_bar: 0,
            first_mark: 0,
            hidden: vec![],
            tacet_staves: vec![],
            music_font: None,
            legacy_pitch: false,
            legacy_octaves: false,
            split_bars: vec![],
            text_extents: Default::default(),
        }
    }
}

/// Parse and engrave a self-contained Rastrum document (no includes).
///
/// Returns the output (possibly with warnings in `output.diagnostics`) or the
/// list of diagnostics if any error prevented engraving.
pub fn engrave(src: &str, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    engrave_project(src, &source::no_loader, opts)
}

/// Parse and engrave a project whose main file may include others.
/// `loader` receives paths relative to the main file's folder.
pub fn engrave_project(src: &str, loader: Loader, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    glyphs::with_font(music_font(opts), || incremental::engrave(&incremental::SourceWorld { main: src, loader }, opts))
}

/// A project evaluated but not laid out, for a host that measures its texts
/// before it engraves (see [`measure`]): the engraving without its music. Each
/// movement that has music has one system, which holds the texts to measure
/// and nothing else. Glyphs that the music font lacks are not reported.
/// Engraving the project next evaluates nothing again.
pub fn outline_project(src: &str, loader: Loader, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    glyphs::with_font(music_font(opts), || incremental::outline(&incremental::SourceWorld { main: src, loader }, opts))
}

/// The music font of these options: the loaded font they name, else Bravura.
fn music_font(opts: &Options) -> &'static glyphs::MusicFont {
    opts.music_font.as_deref().and_then(glyphs::by_key).unwrap_or_else(glyphs::bravura)
}

/// The music font a score asks for, which the host finds and loads before
/// engraving: `#set music(font: …, metadata: …)` in the score, or the
/// host's style overrides.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct MusicFontRequest {
    /// A family name or a font file's path, relative to the main file's folder.
    /// Empty when the score uses Bravura.
    pub font: String,
    /// The SMuFL metadata file's path, if the score names one.
    pub metadata: String,
    /// Axis values for a variable font (`"wght: 500"`): see
    /// [`glyphs::parse_variations`].
    pub variations: Vec<String>,
}

/// The music font a project asks for (see [`MusicFontRequest`]). A work
/// has one music font, set at its top or in `#set score(…)`/`#set part(…)`.
pub fn music_font_request(src: &str, loader: Loader, opts: &Options) -> MusicFontRequest {
    let parsed = parse(src, loader);
    let mut doc = parsed.doc.clone();
    doc.movements.clear();
    let mut quiet = vec![];
    let Some((doc, o)) = for_output(&doc, &parsed.sources, opts, &mut quiet) else { return MusicFontRequest::default() };
    let style = resolve_style(&doc, &parsed.sources, &o, &mut quiet);
    if glyphs::is_bravura(&style.music.font) {
        return MusicFontRequest::default();
    }
    MusicFontRequest { font: style.music.font.trim().to_string(), metadata: style.music.metadata.trim().to_string(), variations: style.music.variations.clone() }
}

/// Warn when the score asks for a music font the host did not load, or the
/// loaded font is missing glyphs or metadata.
pub(crate) fn check_music_font(doc: &ast::Document, style: &Style, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) {
    let span = doc.style.iter().rev().find(|e| e.key.starts_with("music.")).map(|e| e.span).unwrap_or_default();
    let font = music_font(opts);
    if opts.music_font.is_none() || font.key == glyphs::bravura().key {
        if !glyphs::is_bravura(&style.music.font) {
            diagnostic::Builder::push(diags, sources, Diagnostic::warning(sources, span, format!("music font `{}` was not found; using Bravura", style.music.font)))
                .code(codes::W0016)
                .label("not found")
                .help("point rastrum at the font: `--font-path <folder or file>`, `[fonts] paths` in rastrum.toml, or a path such as `#set music(font: \"fonts/Leland.otf\")`")
                .note("in Typst, pass the font itself: `music-font: read(\"Leland.otf\", encoding: none)`");
        }
        return;
    }
    if !font.has_metadata {
        diagnostic::Builder::push(diags, sources, Diagnostic::warning(sources, span, format!("music font `{}` has no SMuFL metadata", font.name)))
            .code(codes::W0016)
            .help("put its `<name>_metadata.json` beside the font file, or name it: `#set music(metadata: \"leland_metadata.json\")`")
            .note("without it, glyph boxes are measured from the outlines and stems attach at the noteheads' edges");
    }
}

/// Warn when the engraving draws glyphs the music font lacks (and so draws
/// from Bravura). Read from the output, so it holds for cached layouts too.
pub(crate) fn check_missing_glyphs(out: &mut Output, doc: &ast::Document, sources: &Sources, opts: &Options) {
    let font = music_font(opts);
    if font.missing.is_empty() {
        return;
    }
    let svgs: Vec<&str> = out.systems.iter().flat_map(|s| std::iter::once(s.svg.as_str()).chain(s.dynamics.values().map(|d| d.svg.as_str()))).collect();
    let used: Vec<&str> = font.missing.iter().copied().filter(|n| svgs.iter().any(|s| s.contains(&format!("id=\"g-{n}\"")))).collect();
    if used.is_empty() {
        return;
    }
    let span = doc.style.iter().rev().find(|e| e.key.starts_with("music.")).map(|e| e.span).unwrap_or_default();
    let n = used.len();
    let mut diags = std::mem::take(&mut out.diagnostics);
    diagnostic::Builder::push(&mut diags, sources, Diagnostic::warning(sources, span, format!("music font `{}` lacks {n} glyph{} this score uses; drawn from Bravura", font.name, if n == 1 { "" } else { "s" })))
        .code(codes::W0016)
        .note(format!("missing: {}", used.join(", ")));
    out.diagnostics = diags;
}

/// W0019: a part hidden from every output (`#show @label: none` outside an
/// output block) while engraving a full score. Hiding is for part scores that
/// carry a part only to cue it; a full score leaves cues out, so the hidden
/// part's music shows nowhere.
pub(crate) fn check_hidden_in_score(doc: &ast::Document, sources: &Sources, style: &Style, opts: &Options, diags: &mut Vec<Diagnostic>) {
    if opts.is_part_score() || style.cues.in_score {
        return;
    }
    let hidden = doc.hidden_parts.iter().chain(doc.movements.iter().flat_map(|m| &m.doc.hidden_parts));
    let mut seen: Vec<&str> = vec![];
    for (h, sp) in hidden {
        if seen.contains(&h.as_str()) {
            continue;
        }
        seen.push(h);
        diagnostic::Builder::push(diags, sources, Diagnostic::warning(sources, *sp, format!("`@{h}` is hidden in a full score, where cues are not drawn, so its music shows nowhere")))
            .code(codes::W0019)
            .help("for a part score that only cues it, add `#set layout(template: \"parts\")`, or engrave the part scores with `rastrum parts` or `--part <label>`")
            .help(format!("to hide it from the full score only, write `#show score: it => {{ show @{h}: none; it }}`; from the part scores only, `#show part: it => {{ show @{h}: none; it }}`"))
            .note("cues appear in part scores only; `#set cues(in-score: on)` draws them in the full score too");
    }
}

/// A part to start from, for a score without music.
pub const STARTER_PART: &str = "#part(flute)[ c4 d e f | g1 |. ]";

/// A warning when no part is written anywhere: the score is valid, but there
/// is nothing to draw, as in a new file.
pub(crate) fn check_no_music(doc: &ast::Document, sources: &Sources, diags: &mut Vec<Diagnostic>) {
    if !doc.parts.is_empty() || doc.movements.iter().any(|m| !m.doc.parts.is_empty()) {
        return;
    }
    let w = diagnostic::Builder::push(diags, sources, Diagnostic::warning(sources, ast::Span::default(), "the score has no music yet")).code(codes::W0023);
    if !doc.movements.is_empty() {
        w.help("parts go inside a movement: `#movement(…)[ #part(flute)[ … ] ]`");
        return;
    }
    let text = sources.text_of("").unwrap_or_default();
    let at = sources.span(0, text.len(), text.len());
    let gap = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    w.help("music goes in a part: `#part(flute)[ … ]`").suggest(at, format!("{gap}{STARTER_PART}\n"), "add a part to start from");
}

/// The most bars on one system that still pass for a snippet: about three or
/// four systems of a page of paper.
const SNIPPET_BARS: usize = 16;

/// I0001: a long score on one system because no page size was chosen. One
/// that says how its page is sized, `auto` included, is taken at its word, as
/// is music embedded in a document, which has a width of its own.
pub(crate) fn check_long_system(doc: &ast::Document, score: &model::Score, style: &Style, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) {
    const SIZES: [&str; 4] = ["page.size", "page.width", "page.height", "page.auto-width"];
    let chosen = |k: &str| doc.style.iter().any(|e| e.key == k) || opts.style.get(k).is_some() || k.split_once('.').is_some_and(|(g, f)| opts.style.get(g).is_some_and(|g| g.get(f).is_some()));
    if opts.line_width_mm.is_some() || opts.width.is_some() || style.layout.template == "blank" || SIZES.iter().any(|k| chosen(k)) || diags.iter().any(|d| d.code == codes::I0001) {
        return;
    }
    // The most bars between two places where a system must end.
    let counts = style.bars_per_system();
    let (mut run, mut longest, mut systems) = (0, 0, 0);
    for m in &score.measures {
        run += usize::from(!m.split_start);
        longest = longest.max(run);
        if m.break_after || counts.get(systems).or(counts.last()).copied().flatten().is_some_and(|n| run >= n) {
            run = 0;
            systems += 1;
        }
    }
    if longest <= SNIPPET_BARS {
        return;
    }
    diagnostic::Builder::push(diags, sources, Diagnostic::info(sources, ast::Span::default(), format!("no page size is set, so {longest} bars go on one long system")))
        .code(codes::I0001)
        .help("to keep one long system, say so with `#set page(paper: \"auto\")`")
        .suggest(sources.span(0, 0, 0), "#set page(paper: \"a4\")\n", "for pages to read or print, name a paper size");
}

/// [`check_long_system`] without engraving: by the settings of the output
/// these options ask for, those in `#set score(…)` or `#set part(…)` included.
pub(crate) fn check_long_output(doc: &ast::Document, score: &model::Score, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) {
    if let Some((doc, opts)) = for_output(doc, sources, opts, &mut vec![]) {
        let style = resolve_style(&doc, sources, &opts, &mut vec![]);
        check_long_system(&doc, score, &style, sources, &opts, diags);
    }
}

/// A part score's `instrument` header field, when the file gives none: the
/// names of the parts it shows, which the title block prints at the top left
/// and the running header on the pages after the first.
fn part_name_header(out: &mut Output, opts: &Options) {
    if !opts.is_part_score() || out.header.get("instrument").is_some_and(|v| v.as_str() != Some("")) || out.parts.is_empty() {
        return;
    }
    let names: Vec<String> = out.parts.iter().map(|n| escape_markup(n)).collect();
    out.header.insert("instrument".into(), serde_json::Value::String(names.join(", ")));
}

/// Widen the narrow `auto` margins of a page that fits the music where the
/// host prints in them: the copyright line at the foot of the first page, and
/// the page numbers and running header of the pages after it. Such a page
/// ends only where a movement starts a new one.
fn room_for_page_text(out: &mut Output) {
    if !out.style.page_fits_music() {
        return;
    }
    let p = &out.style.page;
    let part = out.style.layout.template == "parts";
    let on = |v: &str| v == "on" || (v == "auto" && part);
    let later_pages = out.movements.iter().any(|m| matches!(m.start.as_str(), "page" | "odd-page"));
    let numbers_on_top = p.number_position == "top" || (p.number_position == "auto" && part);
    let copyright = out.header.get("copyright").and_then(|v| v.as_str()).is_some_and(|v| !v.is_empty());
    let header = later_pages && (on(&p.running_header) || (p.page_numbers && numbers_on_top));
    let footer = copyright || (later_pages && p.page_numbers && !numbers_on_top);
    let automatic = |v: &str| style::parse_length_mm(v).is_none();
    if header && automatic(&p.margin_top) {
        out.page.margin_top_mm = style::SNIPPET_MARGIN_WITH_TEXT_MM;
    }
    if footer && automatic(&p.margin_bottom) {
        out.page.margin_bottom_mm = style::SNIPPET_MARGIN_WITH_TEXT_MM;
    }
}

/// Plain text as Typst markup that shows it as it is.
fn escape_markup(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '#' | '*' | '_' | '[' | ']' | '$' | '@' | '<' | '>' | '`' | '~' | '/' | '=' | '-' | '+') {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

/// Labels of the parts of a project that get a part score, without engraving.
pub fn part_score_labels(src: &str, loader: Loader) -> Result<Vec<String>, Vec<Diagnostic>> {
    let parsed = parse(src, loader);
    let (doc, sources, mut diags) = (&parsed.doc, &parsed.sources, parsed.diags.clone());
    check_outputs(doc, sources, &mut diags);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    Ok(part_scores(doc))
}

/// Parse a project, memoized (see [`incremental::parse`]).
pub fn parse(src: &str, loader: Loader) -> std::sync::Arc<incremental::Parsed> {
    incremental::parse(&incremental::SourceWorld { main: src, loader })
}

/// Labels of the parts that get a part score: every part, unless
/// `#set part(@a, @b, …)` rules name some.
pub fn part_scores(doc: &ast::Document) -> Vec<String> {
    let mut only: Option<Vec<String>> = None;
    for b in doc.outputs.iter().chain(doc.movements.iter().flat_map(|m| &m.doc.outputs)) {
        if let ast::OutputTarget::Parts { only: Some(list) } = &b.target {
            let o = only.get_or_insert_with(Vec::new);
            for (h, _) in list {
                if !o.contains(h) {
                    o.push(h.clone());
                }
            }
        }
    }
    // Parts hidden from every output, or from every part score, get none.
    let mut hidden: Vec<&String> = doc.hidden_parts.iter().map(|(h, _)| h).collect();
    for b in &doc.outputs {
        if matches!(b.target, ast::OutputTarget::Parts { only: None }) {
            hidden.extend(b.hidden_parts.iter().map(|(h, _)| h));
        }
    }
    let all: Vec<String> = if doc.movements.is_empty() { doc.parts.iter().map(|p| p.handle.clone()).collect() } else { work::roster(doc).into_iter().map(|p| p.handle).collect() };
    all.into_iter().filter(|h| only.as_ref().map_or(true, |o| o.contains(h)) && !hidden.contains(&h)).collect()
}

/// The players a layout names must be there (E0108).
pub(crate) fn check_players(handles: &[String], sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> bool {
    let missing = opts.parts.iter().flatten().find(|h| opts.parts_by_label && !handles.contains(h));
    if let Some(h) = missing {
        let message = format!("no part is labelled `@{h}`");
        // `layout.melody` in the file: the error is there already.
        if !diags.iter().any(|d| d.message == message) {
            diagnostic::Builder::push(diags, sources, Diagnostic::error(sources, ast::Span::default(), message)).code(codes::E0108).note(format!("the parts are: {}", handles.join(", ")));
        }
    }
    missing.is_none()
}

/// Titles of the movements of a work, in order (empty for a work without
/// `#movement` blocks), without engraving.
pub fn movement_titles(src: &str, loader: Loader) -> Result<Vec<Option<String>>, Vec<Diagnostic>> {
    let parsed = parse(src, loader);
    if parsed.diags.iter().any(|d| d.is_error()) {
        return Err(parsed.diags.clone());
    }
    Ok(work::titles(&parsed.doc))
}

/// Every part label used by `#set part(…)` must name a part.
pub(crate) fn check_outputs(doc: &ast::Document, sources: &Sources, diags: &mut Vec<Diagnostic>) {
    let handles: Vec<String> = if doc.movements.is_empty() { doc.parts.iter().map(|p| p.handle.clone()).collect() } else { work::roster(doc).into_iter().map(|p| p.handle).collect() };
    check_output_blocks(doc.outputs.iter().chain(doc.movements.iter().flat_map(|m| &m.doc.outputs)), &handles, sources, diags);
    let hidden = doc
        .hidden_parts
        .iter()
        .chain(doc.movements.iter().flat_map(|m| &m.doc.hidden_parts))
        .chain(doc.outputs.iter().chain(doc.movements.iter().flat_map(|m| &m.doc.outputs)).flat_map(|b| &b.hidden_parts));
    for (h, sp) in hidden {
        unknown_part(h, *sp, &handles, sources, diags);
    }
    // Part labels in settings: `#set chords(system: (@guitar, @piano))`.
    let docs = || std::iter::once(doc).chain(doc.movements.iter().map(|m| &m.doc));
    for e in docs().flat_map(|d| d.style.iter().chain(d.outputs.iter().flat_map(|b| &b.style))) {
        if !style::LABEL_SETTINGS.contains(&e.key.as_str()) {
            continue;
        }
        for h in style::labels_in(&e.value).unwrap_or_default() {
            unknown_part(&h, label_span(&h, e.span, sources), &handles, sources, diags);
        }
    }
}

/// Where the label `@h` is written in `sp`, or all of `sp`.
fn label_span(h: &str, sp: ast::Span, sources: &Sources) -> ast::Span {
    let text = sources.text_in(sp);
    let whole = |at: usize| !text[at + 1 + h.len()..].starts_with(parser::is_ident_char);
    match text.match_indices(&format!("@{h}")).find(|(at, _)| whole(*at)) {
        Some((at, m)) => ast::Span { start: sp.start + at, end: sp.start + at + m.len() },
        None => sp,
    }
}

/// An error if `h` is not one of `handles`.
fn unknown_part(h: &str, sp: ast::Span, handles: &[String], sources: &Sources, diags: &mut Vec<Diagnostic>) {
    if handles.iter().any(|x| x == h) {
        return;
    }
    let near = model::closest(h, handles).map(str::to_string);
    // The label without its `@`, which a suggestion leaves in place.
    let sp = if sources.text_in(sp).starts_with('@') { ast::Span { start: sp.start + 1, ..sp } } else { sp };
    let mut e = diagnostic::Builder::push(diags, sources, Diagnostic::error(sources, sp, format!("no part is labelled `@{h}`"))).code(codes::E0108).label("unknown part");
    if let Some(n) = near {
        e = e.suggest(sp, n, "a part with a similar label exists");
    }
    e.note(format!("the parts are: {}", handles.join(", ")));
}

/// Every part label in these `#set part(…)` rules must be one of `handles`.
pub(crate) fn check_output_blocks<'a>(outputs: impl Iterator<Item = &'a ast::OutputBlock>, handles: &[String], sources: &Sources, diags: &mut Vec<Diagnostic>) {
    for b in outputs {
        let list: Vec<(String, ast::Span)> = match &b.target {
            ast::OutputTarget::Part(h, sp) => vec![(h.clone(), *sp)],
            ast::OutputTarget::Parts { only: Some(l) } => l.clone(),
            _ => vec![],
        };
        for (h, sp) in list {
            unknown_part(&h, sp, handles, sources, diags);
        }
    }
}

/// The document and options for one output: the full score, or with
/// `opts.part` set, that part's part score. Applies the matching `score` /
/// `parts` blocks over the main file's header, top-level commands and style.
pub(crate) fn for_output(doc: &ast::Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Option<(ast::Document, Options)> {
    let mut d = doc.clone();
    let mut o = opts.clone();
    let apply = |d: &mut ast::Document, b: &ast::OutputBlock| {
        for (k, v) in &b.header {
            match d.header.iter_mut().find(|(hk, _)| hk == k) {
                Some(slot) => slot.1 = v.clone(),
                None => d.header.push((k.clone(), v.clone())),
            }
        }
        d.globals.extend(b.globals.iter().cloned());
        d.style.extend(b.style.iter().cloned());
        d.rules.extend(b.rules.iter().cloned());
        d.hidden_parts.extend(b.hidden_parts.iter().cloned());
    };
    if opts.template.as_deref() == Some("blank") {
        blank_staves(&mut d);
    } else if opts.is_lead_sheet() {
        // The lead-sheet template's settings come first, so the file's own win.
        let defaults = LEAD_SHEET_STYLE.iter().map(|(k, v)| ast::StyleEntry { key: k.to_string(), value: serde_json::Value::String(v.to_string()), span: ast::Span::default() });
        d.style.splice(0..0, defaults);
        // Concert pitch, unless the file says `#transpose(written)`.
        if !d.globals.iter().any(|i| matches!(i, ast::Item::Cmd { cmd: ast::Command::Transpose(_), .. })) {
            d.globals.insert(0, ast::Item::Cmd { cmd: ast::Command::Transpose("concert".into()), span: ast::Span::default() });
        }
        for b in doc.outputs.iter().filter(|b| b.target == ast::OutputTarget::LeadSheet) {
            apply(&mut d, b);
        }
    } else if !opts.is_part_score() {
        for b in doc.outputs.iter().filter(|b| b.target == ast::OutputTarget::Score) {
            apply(&mut d, b);
        }
    } else {
        if let Some(h) = &opts.part {
            if !doc.parts.iter().any(|p| &p.handle == h) {
                let all: Vec<&str> = doc.parts.iter().map(|p| p.handle.as_str()).collect();
                diagnostic::Builder::push(diags, sources, Diagnostic::error(sources, ast::Span::default(), format!("no part is labelled `@{h}`"))).code(codes::E0108).note(format!("the parts are: {}", all.join(", ")));
                return None;
            }
        }
        // Part scores are never condensed and combine empty bars into multi-bar rests.
        for (k, v) in [("condense.enabled", serde_json::Value::Bool(false)), ("rests.multi-rests", serde_json::Value::String("on".into()))] {
            d.style.push(ast::StyleEntry { key: k.into(), value: v, span: ast::Span::default() });
        }
        // One player's part names them at the top of the first page, not
        // before each system. Parts a few players share keep their staves'
        // names, to tell them apart, and so do one player's several staves.
        let shown = d.parts.iter().filter(|p| !d.hidden_parts.iter().any(|(h, _)| h == &p.handle)).count();
        let one = match &opts.parts {
            Some(players) if opts.parts_by_label => players.len() <= 1,
            _ => shown <= 1,
        };
        if opts.part.is_some() || one {
            d.style.push(ast::StyleEntry { key: "names.show".into(), value: serde_json::Value::String("staves".into()), span: ast::Span::default() });
        }
        // `#set part(…)` applies to every part score; `#set part(@a, @b, …)` and
        // `#set part(@a, …)` to the part score of one of those players.
        let named = |x: &str| opts.part.as_deref() == Some(x);
        for b in &doc.outputs {
            if let ast::OutputTarget::Parts { only } = &b.target {
                if only.as_ref().map_or(true, |l| l.iter().any(|(x, _)| named(x))) {
                    apply(&mut d, b);
                }
            }
        }
        for b in &doc.outputs {
            if matches!(&b.target, ast::OutputTarget::Part(x, _) if named(x)) {
                apply(&mut d, b);
            }
        }
        if let Some(h) = &opts.part {
            o.parts = Some(vec![h.clone()]);
        }
    }
    for (k, v) in &opts.info {
        let v = escape_markup(v);
        match d.header.iter_mut().find(|(hk, _)| hk == k) {
            Some(slot) => slot.1 = v,
            None => d.header.push((k.clone(), v)),
        }
    }
    // Hidden parts: read for cues, left out of the staves. The player whose
    // part score this is, and those a layout names, are always shown.
    let named = |h: &String| opts.part.as_ref() == Some(h) || opts.parts_by_label && opts.parts.as_ref().is_some_and(|p| p.contains(h));
    o.hidden = d.hidden_parts.iter().map(|(h, _)| h.clone()).filter(|h| !named(h)).collect();
    o.hidden.dedup();
    Some((d, o))
}

/// Resolve the effective style: defaults, then those of the music font, then the score's `style` blocks,
/// then the host's overrides. Problems become warnings.
pub fn resolve_style(doc: &ast::Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Style {
    let mut layer = serde_json::Map::new();
    for e in &doc.style {
        // A preset replaces the settings written before it, as any later rule
        // does (those written in the same rule come after it: see `set_group`).
        if e.key == "chords.preset" {
            layer.extend(e.value.as_str().and_then(chord_symbols::preset).into_iter().flatten());
        }
        layer.insert(e.key.clone(), e.value.clone());
    }
    let layer = serde_json::Value::Object(layer);
    let base = if opts.document_fonts { serde_json::json!({ "text": { "font": "", "tab-font": "" } }) } else { serde_json::Value::Null };
    let (mut style, mut problems) = Style::resolve(&[&base, &layer, &opts.style]);
    let font = music_font(opts);
    if style.music.use_font_defaults && !font.recommended.is_empty() {
        let recommended = font.recommended.iter().map(|(k, v)| (k.to_string(), (*v).into())).collect();
        (style, problems) = Style::resolve(&[&serde_json::Value::Object(recommended), &base, &layer, &opts.style]);
    }
    // The template this output is engraved with, for the layout and the host.
    if opts.is_part_score() {
        style.layout.template = "parts".into();
    } else if let Some(t) = &opts.template {
        style.layout.template = t.clone();
    }
    if style::paper_size_mm(&style.page.size).is_none() {
        let names: Vec<&str> = style::PAPERS.iter().map(|p| p.0).collect();
        problems.push(format!("unknown paper size `{}` for `page.size`; using a4 (use a name such as {}, `auto`, or `210mm x 297mm`)", style.page.size, names[..6].join(", ")));
    }
    // (Music embedded in a document has a width of its own, and no page.)
    if opts.line_width_mm.is_none() && opts.width.is_none() {
        problems.extend(style.settings_without_paper());
    }
    for p in problems {
        // Point at the offending entry when it came from the source.
        let span = doc
            .style
            .iter()
            .rev()
            .find(|e| p.contains(&format!("`{}`", e.key)))
            .map(|e| e.span)
            .unwrap_or_default();
        // "problem; what happens (hint)": the problem leads, the rest is help.
        let (msg, rest) = p.split_once("; ").map_or((p.clone(), None), |(a, b)| (a.to_string(), Some(b.to_string())));
        let mut w = diagnostic::Builder::push(diags, sources, Diagnostic::warning(sources, span, msg)).code(codes::W0002);
        if let Some(r) = rest {
            w = w.note(r);
        }
        let _ = w;
    }
    style
}

/// Work out the page geometry and the system width in staff spaces.
/// The rules every text starts with: Rastrum's defaults, then the score's
/// own (those of the work, its output blocks and the movement).
pub fn base_rules(doc: &ast::Document) -> Vec<rules::RuleOut> {
    let mut v = rules::defaults();
    v.extend(doc.rules.iter().map(rules::out));
    v
}

pub fn page_for(style: &Style, opts: &Options, staves: usize) -> PageOut {
    let sp = style.staff_space_mm().unwrap_or_else(|| style::auto_staff_space(staves));
    let (w, h) = style.page_size_mm();
    let (mt, mr, mb, ml) = style.margins_mm();
    let fit_width = w.is_none() && opts.line_width_mm.is_none() && opts.width.is_none();
    let line_mm = match (opts.line_width_mm, w) {
        (Some(l), _) => l,
        (None, Some(w)) => w - ml - mr - style.gutter_mm(),
        (None, None) => style::parse_length_mm(&style.page.auto_width).unwrap_or(if style.layout.template == "blank" { style::BLANK_WIDTH_MM } else { f64::INFINITY }),
    };
    let width = opts.width.unwrap_or(if line_mm.is_finite() { line_mm / sp } else { layout::UNBROKEN });
    PageOut {
        width_mm: w,
        height_mm: h,
        margin_top_mm: mt,
        margin_right_mm: mr,
        margin_bottom_mm: mb,
        margin_left_mm: ml,
        gutter_mm: style.gutter_mm(),
        staff_space_mm: sp,
        line_width: width,
        fit_width,
    }
}

/// Parse and check a document without engraving it.
pub fn check(src: &str) -> Vec<Diagnostic> {
    check_project(src, &source::no_loader)
}

/// Parse and check a project without engraving it.
pub fn check_project(src: &str, loader: Loader) -> Vec<Diagnostic> {
    check_project_with(src, loader, &Options::default())
}

/// Parse and check a project with these options.
pub fn check_project_with(src: &str, loader: Loader, opts: &Options) -> Vec<Diagnostic> {
    glyphs::with_font(music_font(opts), || check_project_in_font(src, loader, opts))
}

fn check_project_in_font(src: &str, loader: Loader, opts: &Options) -> Vec<Diagnostic> {
    let parsed = parse(src, loader);
    let (doc, sources, mut diags) = (&parsed.doc, &parsed.sources, parsed.diags.clone());
    if diags.iter().any(|d| d.is_error()) {
        return diags;
    }
    let opts = &opts.for_reading(doc);
    if opts.template.as_deref() != Some("blank") {
        check_no_music(doc, sources, &mut diags);
    }
    if !doc.movements.is_empty() {
        work::check(doc, sources, opts, &mut diags);
        return diags;
    }
    check_outputs(doc, sources, &mut diags);
    let style = resolve_style(doc, sources, opts, &mut diags);
    check_music_font(doc, &style, sources, opts, &mut diags);
    check_hidden_in_score(doc, sources, &style, opts, &mut diags);
    let score = model::build(sources, doc, opts, &style, &mut diags);
    check_long_output(doc, &score, sources, opts, &mut diags);
    diags
}

/// Included files that `files` does not contain yet (paths relative to the
/// main file's folder). Hosts that cannot hand the engraver a loader (Typst)
/// call this repeatedly, reading each missing file, until it returns nothing.
pub fn missing_includes(src: &str, files: &std::collections::HashMap<String, String>) -> Vec<String> {
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| "not loaded".to_string());
    let mut m = parse(src, &loader).failed_loads.clone();
    m.dedup();
    m
}

/// Where an included file belongs in a project: the movement and part it is
/// inside, if any. A file that holds a whole `#movement[ … ]` block belongs to
/// that movement. `None` if the main file does not include it.
pub fn file_owner(src: &str, loader: Loader, file: &str) -> Option<ast::FileOwner> {
    let parsed = parse(src, loader);
    let (doc, sources) = (&parsed.doc, &parsed.sources);
    let mut owner = doc.file_owners.iter().find(|o| o.file == file)?.clone();
    if owner.movement.is_none() {
        owner.movement = doc.movements.iter().position(|m| sources.file_of(m.span.start).name == file);
    }
    Some(owner)
}

/// Every file a project includes, relative to the main file's folder.
pub fn project_files(src: &str, loader: Loader) -> Vec<String> {
    parse(src, loader).sources.files.iter().skip(1).map(|f| f.name.clone()).collect()
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    const BLUES: &str = "#key(f, major)\n#meter(4/4)\n#part(tenor, instrument: tenor-sax)[\n  c4 d e f | g1 | a4 g f e | d1 | c4 d e f | g1 | a4 g f e | d1 | c4 d e f | g1 | a4 g f e | d1 |.\n]\n";

    fn bars(out: &Output) -> Vec<i32> {
        out.systems.iter().map(|s| s.measures.1 - s.measures.0 + 1).collect()
    }

    #[test]
    fn snippet_margins_leave_room_for_page_text() {
        let vertical = |src: &str| {
            let out = engrave(src, &Options::default()).unwrap();
            (out.page.margin_top_mm, out.page.margin_bottom_mm)
        };
        let music = "#part(flute)[ c1 |. ]";
        assert_eq!(vertical(&format!("#set page(paper: \"auto\")\n{music}")), (4.0, 4.0));
        assert_eq!(vertical(&format!("#set page(paper: \"auto\")\n#set info(copyright: [2026])\n{music}")), (4.0, 10.0));
        assert_eq!(vertical(&format!("#set page(paper: \"auto\", margin: 5mm)\n#set info(copyright: [2026])\n{music}")), (5.0, 5.0));
        assert_eq!(vertical(&format!("#set page(paper: \"a4\")\n#set info(copyright: [2026])\n{music}")), (15.0, 18.0));
        // Movements on new pages: page numbers at the foot, or at the top.
        let two = format!("#movement(a)[ {music} ]\n#movement(b)[ {music} ]");
        assert_eq!(vertical(&format!("#set page(paper: \"auto\")\n{two}")), (4.0, 4.0));
        let two = format!("#set movements(start: page)\n{two}");
        assert_eq!(vertical(&format!("#set page(paper: \"auto\")\n{two}")), (4.0, 10.0));
        assert_eq!(vertical(&format!("#set page(paper: \"auto\", number-position: top)\n{two}")), (10.0, 4.0));
        assert_eq!(vertical(&format!("#set page(paper: \"auto\", numbering: none)\n{two}")), (4.0, 4.0));
    }

    /// The width of each system, in staff spaces.
    fn system_widths(out: &Output) -> Vec<f64> {
        out.systems.iter().map(|s| (s.width * 10.0).round() / 10.0).collect()
    }

    #[test]
    fn an_auto_page_is_one_long_system() {
        let music = |brk: &str| format!("#part(flute)[ {} {brk} {} c1 |. ]", "c8 d e f g f e d | ".repeat(20), "c8 d e f g f e d | ".repeat(16));
        let long = engrave(&music(""), &Options::default()).unwrap();
        assert_eq!(bars(&long), vec![37]);
        assert_eq!(long.page.width_mm, None);
        // `height: auto` alone sets no width to break at.
        assert_eq!(bars(&engrave(&format!("#set page(height: auto)\n{}", music("")), &Options::default()).unwrap()), vec![37]);
        // A `#break` still ends a system, and the systems share a right edge.
        let two = engrave(&music("#break"), &Options::default()).unwrap();
        assert_eq!(bars(&two), vec![20, 17]);
        let e = system_widths(&two);
        assert_eq!(e[0], e[1]);
        assert!(two.systems[0].width < long.systems[0].width);
        // So do those of `bars-per-system`; `ragged` leaves them as they are.
        let four = engrave(&format!("#set layout(bars-per-system: 9)\n{}", music("")), &Options::default()).unwrap();
        assert_eq!(bars(&four), vec![9, 9, 9, 9, 1]);
        let e = system_widths(&four);
        assert!(e[..4].iter().all(|x| *x == e[0]) && e[4] < e[0], "{e:?}");
        let ragged = engrave(&format!("#set spacing(justify: \"ragged\")\n{}", music("#break")), &Options::default()).unwrap();
        let e = system_widths(&ragged);
        assert!(e[0] != e[1], "{e:?}");
    }

    #[test]
    fn a_width_with_an_auto_height_is_one_tall_page_of_full_systems() {
        let music = format!("#part(flute)[ {} c1 |. ]", "c8 d e f g f e d | ".repeat(20));
        let systems = |set: &str| engrave(&format!("{set}\n{music}"), &Options::default()).unwrap();
        let tall = systems("#set page(paper: \"a4\", height: auto)");
        assert_eq!((tall.page.width_mm, tall.page.height_mm), (Some(210.0), None));
        // The systems are those of the paper.
        let paper = systems("#set page(paper: \"a4\")");
        assert!(tall.systems.len() > 2);
        assert!(tall.systems.iter().map(|s| &s.svg).eq(paper.systems.iter().map(|s| &s.svg)));
        // `auto-width`: longer music fills it, shorter keeps its own width.
        let max = systems("#set page(auto-width: 120mm)");
        let e = system_widths(&max);
        assert!(e.len() > 2 && e[..e.len() - 1].iter().all(|x| *x == e[0]), "{e:?}");
        let short = |set: &str| engrave(&format!("{set}\n#part(flute)[ c1 |. ]"), &Options::default()).unwrap().systems[0].width;
        assert_eq!(short("#set page(auto-width: 120mm)"), short(""));
    }

    #[test]
    fn movements_share_a_page_of_auto_height() {
        let starts = |set: &str| {
            let src = format!("{set}\n#movement(a)[ #part(fl)[ c1 |. ] ]\n#movement(b)[ #part(fl)[ c1 |. ] ]");
            engrave(&src, &Options::default()).unwrap().movements[1].start.clone()
        };
        assert_eq!(starts(""), "system");
        assert_eq!(starts("#set page(width: 180mm)"), "system");
        assert_eq!(starts("#set page(paper: \"a4\")"), "page");
        assert_eq!(starts("#set movements(start: page)"), "page");
    }

    #[test]
    fn the_page_fits_the_music_unless_a_size_is_set() {
        let page = |set: &str| {
            let out = engrave(&format!("{set}\n#part(flute)[ c1 |. ]"), &Options::default()).unwrap();
            (out.page.width_mm, out.page.height_mm, out.diagnostics.len())
        };
        assert_eq!(page(""), (None, None, 0));
        assert_eq!(page("#set page(margin: 10mm)"), (None, None, 0));
        assert_eq!(page("#set page(paper: \"a5\")"), (Some(148.0), Some(210.0), 0));
        assert_eq!(page("#set page(width: 180mm)"), (Some(180.0), None, 0));
        assert_eq!(page("#set page(width: 100mm, height: 120mm)"), (Some(100.0), Some(120.0), 0));
        // Settings of the paper, with no paper to apply them to.
        assert_eq!(page("#set page(flipped: true)"), (None, None, 1));
        assert_eq!(page("#set page(binding: \"duplex\")"), (None, None, 1));
        assert_eq!(page("#set layout(template: \"blank\", blank-pages: 2)"), (None, None, 1));
        assert_eq!(page("#set page(paper: \"a5\", flipped: true, binding: \"duplex\")").2, 0);
    }

    #[test]
    fn part_layout_names_the_part_at_the_top_not_before_the_systems() {
        let src = "#set info(title: [Duo])\n#part(fl, name: \"Flute 1*\")[ c1 |. ]\n#part(cl, name: \"Clarinet\")[ c1 |. ]\n";
        let part = engrave(src, &Options { part: Some("fl".into()), ..Default::default() }).unwrap();
        assert_eq!(part.style.names.show, "staves");
        assert_eq!(part.header["instrument"], "Flute 1\\*");
        assert_eq!(part.style.layout.template, "parts");
        // The full score keeps its names and has no part name.
        let score = engrave(src, &Options::default()).unwrap();
        assert_ne!(score.style.names.show, "none");
        assert!(score.header.get("instrument").is_none());
        // The file's own part name wins; `#set part(…)` can bring names back.
        let own = format!("#set info(instrument: [Flute])\n#set part(names: (show: full))\n{src}");
        let part = engrave(&own, &Options { part: Some("fl".into()), ..Default::default() }).unwrap();
        assert_eq!(part.header["instrument"], "Flute");
        assert_eq!(part.style.names.show, "full");
        // A part score several players share keeps their staves' names.
        let shared = engrave(src, &Options { template: Some("parts".into()), ..Default::default() }).unwrap();
        assert_ne!(shared.style.names.show, "none");
        assert_eq!(shared.header["instrument"], "Flute 1\\*, Clarinet");
        // In a work with movements too.
        let work = "#movement(a)[ #part(fl, name: \"Flute\")[ c1 |. ] ]\n#movement(b)[ #part(fl, name: \"Flute\")[ d1 |. ] ]\n";
        let part = engrave(work, &Options { part: Some("fl".into()), ..Default::default() }).unwrap();
        assert_eq!(part.header["instrument"], "Flute");
    }

    #[test]
    fn show_rule_hides_instrument_names() {
        let duo = "#part(fl, name: \"Flute\")[ c1 |. ]\n#part(cl, name: \"Clarinet\")[ c1 |. ]\n";
        let shown = engrave(duo, &Options::default()).unwrap();
        for rule in ["#show names: none", "#show instrument-name: none"] {
            let out = engrave(&format!("{rule}\n{duo}"), &Options::default()).unwrap();
            assert_eq!(out.style.names.show, "none", "{rule}");
            assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
            // No room is kept for them.
            assert!(out.systems[0].svg != shown.systems[0].svg);
        }
        // In `#set score(…)` it hides them from the full score only.
        let src = format!("#show score: it => {{ show names: none; it }}\n#set part(names: (show: full))\n{duo}");
        assert_eq!(engrave(&src, &Options::default()).unwrap().style.names.show, "none");
        assert_eq!(engrave(&src, &Options { part: Some("fl".into()), ..Default::default() }).unwrap().style.names.show, "full");
        // A set rule after it brings them back.
        let back = engrave(&format!("#show names: none\n#set names(show: short)\n{duo}"), &Options::default()).unwrap();
        assert_eq!(back.style.names.show, "short");
        // `names` styles their text too.
        let styled = engrave(&format!("#show names: set text(style: \"italic\")\n{duo}"), &Options::default()).unwrap();
        assert!(styled.diagnostics.is_empty(), "{:?}", styled.diagnostics);
        assert_eq!(styled.style.names.show, shown.style.names.show);
        // In music it is an error: names are hidden from a whole output.
        let in_music = engrave("#part(fl)[ #show names: none\n c1 |. ]\n#part(cl)[ c1 |. ]", &Options::default()).unwrap_err();
        assert!(in_music.iter().any(|d| d.message.contains("whole output")), "{in_music:?}");
    }

    #[test]
    fn page_sides_and_binding_settings() {
        let out = engrave("#set page(paper: \"a4\", binding: \"booklet\", gutter: 6mm, first-side: left, title-page: off)\n#part(fl)[ c1 |. ]", &Options::default()).unwrap();
        assert_eq!((out.style.page.binding.as_str(), out.style.page.first_side.as_str(), out.style.page.title_page.as_str()), ("booklet", "left", "off"));
        assert_eq!(out.page.gutter_mm, 6.0);
        // The gutter narrows the systems, and counts only with a binding.
        let plain = engrave("#set page(paper: \"a4\", gutter: 6mm)\n#part(fl)[ c1 |. ]", &Options::default()).unwrap();
        assert_eq!(plain.page.gutter_mm, 0.0);
        assert!((plain.page.line_width - out.page.line_width) * out.page.staff_space_mm > 5.9);
        let bad = engrave("#set page(binding: \"spiral\")\n#part(fl)[ c1 |. ]", &Options::default()).unwrap();
        assert!(bad.diagnostics.iter().any(|d| d.message.contains("page.binding")), "{:?}", bad.diagnostics);
    }

    /// A score of `n` parts of the given instrument, on several systems.
    fn many_parts(n: usize, instrument: &str, set: &str) -> String {
        let mut src = format!("#set page(paper: \"a4\")\n{set}\n");
        for i in 0..n {
            src += &format!("#part(p{i}, instrument: {instrument})[ {} ]\n", "c8 d e f g f e d | ".repeat(24));
        }
        src
    }

    fn dividers(src: &str, o: &Options) -> Vec<bool> {
        let out = engrave(src, o).unwrap();
        assert!(out.systems.len() > 1, "one system only");
        out.systems.iter().map(|s| s.divider.is_some()).collect()
    }

    #[test]
    fn system_dividers_in_large_scores() {
        let o = Options::default();
        let on = |src: &str| {
            let d = dividers(src, &o);
            // Never above the first system; the others all agree.
            assert!(!d[0]);
            assert!(d[1..].iter().all(|x| *x == d[1]));
            d[1]
        };
        assert!(on(&many_parts(10, "flute", "")));
        assert!(!on(&many_parts(9, "flute", "")));
        assert!(!on(&many_parts(10, "soprano", "")), "choral scores keep their staves");
        assert!(!on(&many_parts(10, "flute", "#set system-dividers(show: none)")));
        assert!(on(&many_parts(2, "flute", "#set system-dividers(show: all)")));
        assert!(on(&many_parts(4, "flute", "#set system-dividers(min-parts: 4)")));
        // Part scores have none.
        let part = Options { part: Some("p0".into()), ..Options::default() };
        assert!(dividers(&many_parts(10, "flute", ""), &part).iter().all(|d| !d));
    }

    #[test]
    fn system_divider_glyphs() {
        let width = |set: &str| {
            let out = engrave(&many_parts(2, "flute", &format!("#set system-dividers(show: all, {set})")), &Options::default()).unwrap();
            assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
            // The standalone SVG draws them too, without overlapping systems.
            assert!(out.to_combined_svg(out.style.page.system_gap, 10.0).contains("</svg>"));
            out.systems[1].divider.as_ref().unwrap().ink
        };
        let (n, l, x) = (width("length: normal"), width("length: long"), width("length: extra-long, side: both"));
        assert!(n < l && l < x, "{n} {l} {x}");
        let bad = engrave(&many_parts(2, "flute", "#set system-dividers(side: \"top\")"), &Options::default()).unwrap();
        assert!(bad.diagnostics.iter().any(|d| d.message.contains("system-dividers.side")), "{:?}", bad.diagnostics);
    }

    #[test]
    fn lead_sheet_template_from_the_file() {
        let src = format!("#set layout(template: \"lead-sheet\")\n{BLUES}");
        let out = engrave(&src, &Options::default()).unwrap();
        assert_eq!(bars(&out), vec![4, 4, 4]);
        assert_eq!(out.style.names.show, "none");
        // Concert pitch: the tenor sax's written key (G major) is not used.
        let written = engrave(BLUES, &Options::default()).unwrap();
        assert_ne!(out.systems[0].svg, written.systems[0].svg);
    }

    const BAND: &str = "#key(e, minor)\n#meter(4/4)\n#part(voice)[ e'4 f g a | b1 |. ]\n#part(flute)[ e''1 | d |. ]\n#part(guitar)[ #chords[ Em s1 D7 s1 ] e1 | d |. ]\n#part(bass)[ #chords[ C s1 ] e1 | d |. ]\n";

    /// The parts of a lead sheet, and how many chord symbols it has.
    fn lead_sheet(src: &str, opts: &Options) -> (String, usize) {
        let opts = Options { template: opts.template.clone().or(Some("lead-sheet".into())), ..opts.clone() };
        let xml = musicxml::export(src, &source::no_loader, &opts).unwrap().files.remove(0).xml;
        let names: Vec<&str> = xml.split("<part-name").skip(1).map(|t| t.split(['>', '<']).nth(1).unwrap()).collect();
        (names.join(", "), xml.matches("<harmony").count())
    }

    #[test]
    fn the_melody_of_a_lead_sheet() {
        let voice = format!("#set layout(melody: @voice)\n{BAND}");
        // The first other part with chord symbols lends them.
        assert_eq!(lead_sheet(&voice, &Options::default()), ("Voice".into(), 2));
        let two = format!("#set lead-sheet(layout: (melody: (@flute, @voice)))\n#chords[ G s1 ]\n{BAND}");
        assert_eq!(lead_sheet(&two, &Options::default()), ("Voice, Flute".into(), 2));
        // The melody's own symbols are kept: none are borrowed.
        let bass = format!("#set layout(melody: @bass)\n{BAND}");
        assert_eq!(lead_sheet(&bass, &Options::default()), ("Bass".into(), 1));
        let hidden = format!("#show chords: none\n{voice}");
        assert_eq!(lead_sheet(&hidden, &Options::default()).1, 0);
        // Without a melody, and in other outputs, every part stays.
        assert_eq!(lead_sheet(BAND, &Options::default()).0.split(", ").count(), 4);
        assert_eq!(lead_sheet(&voice, &Options { template: Some("score".into()), ..Default::default() }).0.split(", ").count(), 4);
        // Editors still read the whole band.
        let src = format!("#set layout(template: \"lead-sheet\", melody: @voice)\n{BAND}");
        let events = analysis::analyze(&src, &source::no_loader, &Options::default()).events;
        assert_eq!(events.iter().filter(|e| e.kind == "note").count(), 11);
        // The host's setting and its parts win.
        let host = Options { style: serde_json::json!({"layout.melody": "@flute"}), ..Default::default() };
        assert_eq!(lead_sheet(&voice, &host).0, "Flute");
        let parts = Options { parts: Some(vec!["guitar".into()]), parts_by_label: true, ..Default::default() };
        assert_eq!(lead_sheet(&voice, &parts).0, "Guitar");
    }

    #[test]
    fn a_lead_sheet_has_its_own_rules() {
        let src = format!("#set lead-sheet(layout: (bars-per-system: 1))\n#show lead-sheet: set names(show: full)\n{BAND}");
        let sheet = engrave(&src, &Options { template: Some("lead-sheet".into()), ..Default::default() }).unwrap();
        assert_eq!((bars(&sheet), sheet.style.names.show.as_str()), (vec![1, 1], "full"));
        assert_eq!(engrave(&src, &Options::default()).unwrap().style.layout.bars_per_system, "auto");
    }

    #[test]
    fn melodies_that_cannot_be_chosen() {
        let errors = |set: &str, body: &str| -> Vec<String> {
            let opts = Options { template: Some("lead-sheet".into()), ..Default::default() };
            engrave(&format!("{set}\n{body}"), &opts).unwrap_err().into_iter().filter(|d| d.is_error()).map(|d| d.message).collect()
        };
        assert_eq!(errors("#set layout(melody: @voce)", BAND), ["no part is labelled `@voce`"]);
        assert_eq!(errors("#set part(layout: (melody: @voice))", BAND), ["there is no melody to choose in the part scores"]);
        assert_eq!(errors("#show score: set layout(melody: @voice)", BAND), ["there is no melody to choose in the full score"]);
        for set in ["#set layout(melody: @voice)", "#set lead-sheet(layout: (melody: @voice))"] {
            assert_eq!(errors("", &format!("#movement(a)[ {set} {BAND} ]")), ["the melody cannot be chosen in a movement"], "{set}");
        }
    }

    #[test]
    fn the_melody_of_a_work() {
        let src = "#set layout(template: \"lead-sheet\", melody: (@voice, @flute))\n#movement(a)[ #part(voice)[ c'1 |. ] #part(bass)[ c1 |. ] ]\n#movement(b)[ #part(bass)[ c1 |. ] ]\n#movement(c)[ #part(flute)[ c'1 |. ] #part(bass)[ c1 |. ] ]\n";
        let out = engrave(src, &Options::default()).unwrap();
        assert_eq!(out.systems.iter().map(|s| s.staves.len()).collect::<Vec<_>>(), [1, 1]);
    }

    #[test]
    fn the_file_wins_over_the_template_and_the_host_over_the_file() {
        let src = format!("#set layout(template: \"lead-sheet\", bars-per-system: 3)\n#set names(show: full)\n{BLUES}");
        let out = engrave(&src, &Options::default()).unwrap();
        assert_eq!(bars(&out), vec![3, 3, 3, 3]);
        assert_eq!(out.style.names.show, "full");
        let score = engrave(&src, &Options { template: Some("score".into()), ..Default::default() }).unwrap();
        assert_eq!(score.style.names.show, "full");
        assert_eq!(score.style.layout.template, "score");
        assert_eq!(out.style.layout.template, "lead-sheet");
        let via_style = engrave(BLUES, &Options { style: serde_json::json!({"layout.template": "lead-sheet"}), ..Default::default() }).unwrap();
        assert_eq!(bars(&via_style), vec![4, 4, 4]);
    }

    #[test]
    fn parts_template_from_the_file() {
        let src = "#set layout(template: \"parts\")\n#set part(layout: (bars-per-system: 2))\n#meter(4/4)\n#part(fl1)[ c1 | d | e | f |. ]\n#part(fl2)[ c1 | d | e | f |. ]\n";
        let out = engrave(src, &Options::default()).unwrap();
        assert_eq!(bars(&out), vec![2, 2]);
        assert_eq!(out.style.rests.multi_rests, "on");
        let score = engrave(src, &Options { template: Some("score".into()), ..Default::default() }).unwrap();
        assert_eq!(score.style.layout.bars_per_system, "auto");
    }

    #[test]
    fn blank_template_keeps_the_staves_and_drops_the_music() {
        let src = "#set layout(template: \"blank\")\n#key(d, major)\n#meter(3/4)\n#tempo(4=60)\n#part(violin)[ d4 e f | g2. ]\n#part(piano)[ #staff[ c4 d e ] #staff[ #clef(bass) c,4 d e ] ]\n";
        let out = engrave(src, &Options::default()).unwrap();
        assert_eq!(out.style.layout.template, "blank");
        assert_eq!(bars(&out), vec![1, 1, 1]);
        assert_eq!(out.systems[0].staves.len(), 3);
        assert!(out.systems.iter().all(|s| !s.svg.contains("noteheadBlack") && s.texts.iter().all(|t| t.role != "tempo")));
        // No parts: one staff.
        let plain = engrave("#set page(paper: \"a4\")\n#set layout(template: \"blank\", blank-pages: 2)", &Options::default()).unwrap();
        assert_eq!(plain.systems[0].staves.len(), 1);
        assert_eq!(plain.style.layout.blank_pages, 2);
        assert!(plain.diagnostics.is_empty());
    }

    #[test]
    fn integer_settings_from_set_rules() {
        let out = engrave("#set bar-numbers(interval: 10)\n#part(fl)[ c1 ]", &Options::default()).unwrap();
        assert_eq!(out.style.bar_numbers.interval, 10);
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn bars_for_each_system() {
        let of = |list: &str, music: &str| bars(&engrave(&format!("#set layout(bars-per-system: {list})\n#meter(4/4)\n#part(flute)[ {music} |. ]"), &Options::default()).unwrap());
        let music = ["c1"; 13].join(" | ");
        assert_eq!(of("(3, 2, 4)", &music), [3, 2, 4, 4]);
        assert_eq!(of("(3,)", &music), [3, 3, 3, 3, 1]);
        assert_eq!(of("(20, 2)", &music), [13]);
        // The width decides the rest, and a break ends a system early.
        assert_eq!(of("(3, 2, auto)", &music), [3, 2, 8]);
        assert_eq!(of("(3, 2, 4)", &music.replacen("c1 |", "c1 | c1 #break |", 1)), [2, 2, 4, 4, 2]);
        let a5 = Options { style: serde_json::json!({"page.size": "a5", "layout.bars-per-system": "1, 2, auto"}), ..Default::default() };
        let paper = bars(&engrave(&format!("#part(flute)[ {music} |. ]"), &a5).unwrap());
        assert!(paper.len() > 2 && paper[..2] == [1, 2] && paper.iter().sum::<i32>() == 13, "{paper:?}");
        // A bar that does not fit goes on the next system.
        let full = ["c16 d e f g a b c c, d e f g a b c,"; 6].join(" | ");
        let tight = bars(&engrave(&format!("#part(flute)[ {full} |. ]"), &Options { style: serde_json::json!({"page.size": "a5", "layout.bars-per-system": "(6, 1)"}), ..Default::default() }).unwrap());
        assert!(tight[0] < 6 && tight[1] == 1, "{tight:?}");
    }

    #[test]
    fn values_that_are_no_layout() {
        for (key, bad) in [("bars-per-system", "(4, 0)"), ("bars-per-system", "(auto, 4)"), ("systems-per-page", "2.5"), ("systems-per-page", "(2, 3)"), ("indent", "auto"), ("page-turns", "maybe")] {
            let out = engrave(&format!("#set page(paper: \"a4\")\n#set layout({key}: {bad})\n#part(fl)[ c1 |. ]"), &Options::default()).unwrap();
            assert!(out.diagnostics.iter().any(|d| d.message.contains(&format!("`layout.{key}`"))), "{key}: {bad} {:?}", out.diagnostics);
        }
        let out = engrave("#set page(paper: \"auto\")\n#set layout(systems-per-page: 2)\n#part(fl)[ c1 |. ]", &Options::default()).unwrap();
        assert!(out.diagnostics.iter().any(|d| d.message.contains("layout.systems-per-page")), "{:?}", out.diagnostics);
    }

    /// The seconds to turn the page after each system.
    fn turns(music: &str, set: &str, opts: &Options) -> Vec<Option<f64>> {
        let src = format!("#set page(paper: \"a5\")\n#set layout(bars-per-system: 2{set})\n#meter(4/4)\n#tempo(4=60)\n{music}");
        engrave(&src, opts).unwrap().systems.iter().map(|s| s.turn).collect()
    }

    #[test]
    fn time_to_turn_the_page() {
        let part = Options { template: Some("parts".into()), ..Default::default() };
        let flute = "#part(flute)[ c'1 | c2 r | r4 c2. | c1 | R1 | c1 | c1 | R1 | #tempo(4=120) R1 | c |. ]";
        assert_eq!(turns(flute, "", &part), [3.0, 4.0, 0.0, 4.0, 0.0].map(Some));
        assert_eq!(turns(flute, "", &Options::default()), [None; 5]);
        assert_eq!(turns(flute, ", page-turns: none", &part), [None; 5]);
        assert!(turns(flute, ", page-turns: rests", &Options::default()).iter().all(Option::is_some));
        // One hand is enough, but every player has to rest.
        let piano = "#part(piano)[ #staff[ c'1 | c | c | c |. ] #staff[ c1 | c2 r | r2 c | c1 |. ] ]";
        assert_eq!(turns(piano, "", &part)[0], Some(4.0));
        let two = "#part(fl1)[ c'1 | c | c | c |. ]\n#part(fl2)[ c'1 | c2 r | r2 c | c1 |. ]";
        assert_eq!(turns(two, "", &part)[0], Some(0.0));
    }

    #[test]
    fn later_systems_are_indented() {
        let first_x = |set: &str| -> Vec<f64> {
            let out = engrave(&format!("#set page(paper: \"a5\")\n#set layout(bars-per-system: 1{set})\n#part(fl)[ c1 | c |. ]"), &Options { part: Some("fl".into()), ..Default::default() }).unwrap();
            out.systems.iter().map(staff_start).collect()
        };
        assert_eq!(first_x(", first-indent: 0").iter().map(|x| x.round()).collect::<Vec<_>>(), [0.0, 0.0]);
        assert_eq!(first_x(", first-indent: 0, indent: 5").iter().map(|x| x.round()).collect::<Vec<_>>(), [5.0, 5.0]);
        assert_eq!(first_x(", indent: 5").iter().map(|x| x.round()).collect::<Vec<_>>(), [11.0, 5.0]);
        assert_eq!(first_x(", first-indent: 3, indent: 5").iter().map(|x| x.round()).collect::<Vec<_>>(), [8.0, 5.0]);
    }

    #[test]
    fn bars_per_system_with_a_forced_break() {
        let src = "#set layout(bars-per-system: 4)\n#meter(4/4)\n#part(flute)[ c1 | d | e break | f | g | a | b | c' |. ]\n";
        let out = engrave(src, &Options::default()).unwrap();
        assert_eq!(bars(&out), vec![3, 4, 1]);
    }

    /// Where the staves of a system start: its first line is a staff line.
    fn staff_start(s: &crate::render::SystemOut) -> f64 {
        let (_, at) = s.svg.split_once("<line x1=\"").expect("a staff line");
        at.split('"').next().unwrap().parse().unwrap()
    }

    /// Where the staves of each system start: `layout.first-indent` moves the
    /// first system of every movement.
    #[test]
    fn first_system_indent() {
        let starts = |src: &str, opts: &Options| -> Vec<f64> {
            let out = engrave(src, opts).unwrap_or_else(|d| panic!("{d:?}"));
            assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
            out.systems.iter().map(staff_start).collect()
        };
        let near = |a: &[f64], b: &[f64]| assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02), "{a:?} is not {b:?}");
        let part = Options { part: Some("vn".into()), ..Options::default() };
        let page = "#set page(paper: \"a5\", staff-space: 2mm)\n";
        let music = "#part(vn, name: \"Violin\", short: \"Vn.\")[ c'1 | d break | e | f |. ]\n#part(vc, name: \"Violoncello\", short: \"Vc.\")[ c1 | d | e | f |. ]\n";
        let set = |v: &str| format!("{page}#set layout(first-indent: {v})\n{music}");
        // A part on paper: six spaces, or as many as asked for, or a length.
        near(&starts(&format!("{page}{music}"), &part), &[6.0, 0.0]);
        near(&starts(&set("0"), &part), &[0.0, 0.0]);
        near(&starts(&set("10"), &part), &[10.0, 0.0]);
        near(&starts(&set("15mm"), &part), &[7.5, 0.0]);
        near(&starts(&set("\"15mm\""), &part), &[7.5, 0.0]);
        // Half the line at most: (148 - 30) / 2 mm.
        near(&starts(&set("900"), &part), &[29.5, 0.0]);
        // Every movement.
        let work = format!("{page}#movement[ {music} ]\n#movement[ {music} ]");
        near(&starts(&work, &part), &[6.0, 0.0, 6.0, 0.0]);
        // A page that fits the music, a snippet and a lead sheet are not
        // indented unless the file says so.
        near(&starts(music, &part), &[0.0, 0.0]);
        near(&starts(&format!("#set layout(first-indent: 6)\n{music}"), &part), &[6.0, 0.0]);
        near(&starts(&format!("{page}{music}"), &Options { line_width_mm: Some(118.0), ..part.clone() }), &[0.0, 0.0]);
        near(&starts(&format!("{page}#set layout(template: \"lead-sheet\")\n#part(vn)[ c'1 | d break | e | f |. ]"), &Options::default()), &[0.0, 0.0]);
        // In a full score the names indent it; the setting is the least.
        let auto = starts(&format!("{page}{music}"), &Options::default());
        near(&starts(&set("0"), &Options::default()), &auto);
        near(&starts(&set("1"), &Options::default()), &auto);
        near(&starts(&set("20"), &Options::default()), &[auto[1] + 20.0, auto[1]]);
        // Not a length.
        for bad in ["foo", "-3"] {
            let out = engrave(&set(bad), &part).unwrap();
            assert!(out.diagnostics.iter().any(|d| d.message.contains("layout.first-indent")), "{bad}: {:?}", out.diagnostics);
            assert_eq!(out.style.layout.first_indent, "auto");
        }
    }

    #[test]
    fn break_inside_a_bar_divides_it_between_systems() {
        let src = "#meter(4/4)\n#part(flute)[ c1 | d2 break e4 f | g1 |. ]\n";
        let out = engrave(src, &Options::default()).unwrap();
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // Bar 2 ends the first system and begins the second.
        assert_eq!(out.systems.len(), 2);
        assert_eq!(out.systems[0].measures, (1, 2));
        assert_eq!(out.systems[1].measures, (2, 3));
        assert!(out.systems[1].texts.iter().any(|t| t.text == "(2)"), "the bar number is in parentheses");
        // No split-bar mark or page rule in a full score; both in the part.
        assert!(!out.systems[0].keep_with_next);
        let part = engrave(src, &Options { part: Some("flute".into()), ..Options::default() }).unwrap();
        assert!(part.systems[0].keep_with_next);
    }

    /// A system can be drawn with its staves farther apart: barlines still
    /// reach from the first to the last, and texts go with their staves.
    #[test]
    fn systems_can_be_spread() {
        let src = "#set page(paper: \"a4\")\n#meter(4/4)\n#part(flute)[ c'4^\"dolce\" d e f |. ]\n#part(violin)[ c'4 d e f |. ]\n#part(piano)[\n  #staff[ c4 d e f |. ]\n  #staff[ #clef(bass) c1_\"sotto\" |. ]\n]\n";
        let out = engrave(src, &Options::default()).unwrap();
        let sys = &out.systems[0];
        let spread = sys.spread.as_ref().unwrap();
        // Between families 1.5, inside the piano 0.5.
        assert_eq!(spread.weight, 3.5);
        assert_eq!(spread.svg(&sys.svg, 0.0), sys.svg);
        // The line at the start of the system: the first to go through all.
        let line = |svg: &str| {
            let attr = |l: &str, a: &str| l.split(&format!("{a}=\"")).nth(1).and_then(|v| v.split('"').next()).unwrap().parse::<f64>().unwrap();
            svg.split("<line").skip(1).map(|l| (attr(l, "y1"), attr(l, "y2"))).map(|(a, b)| (a, b - a)).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap()
        };
        let (near, far) = (line(&sys.svg), line(&spread.svg(&sys.svg, 2.0)));
        assert!((far.0 - near.0).abs() < 1e-3 && (far.1 - near.1 - 7.0).abs() < 1e-3, "{near:?} {far:?}");
        let rise = |t: &str| sys.texts.iter().find(|x| x.text.contains(t)).unwrap().rise;
        assert_eq!((rise("dolce"), (rise("sotto") * 1e6).round() / 1e6), (0.0, 3.5));
        assert_eq!(system_id(sys.svg.as_bytes()), system_id(spread.svg(&sys.svg, 5.0).as_bytes()));
        // As close as they may be: staves of plain notes come from
        // `staves.gap` to `staves.least-gap`, the piano's dynamics line aside.
        let least = engrave(src, &Options { style: serde_json::json!({"staves.gap": 4, "staves.gap-within-part": 4}), ..Default::default() }).unwrap();
        assert!(spread.close > 1.0 && (sys.height - spread.close - least.systems[0].height).abs() < 1e-6, "{}", spread.close);
        let (closed, least) = (line(&spread.svg(&sys.svg, -1.0)), line(&least.systems[0].svg));
        assert!((closed.0 - least.0).abs() < 2e-3 && (closed.1 - least.1).abs() < 2e-3, "{closed:?} {least:?}");
        // One staff has nothing to spread, nor has a page that fits the music.
        assert!(engrave("#set page(paper: \"a4\")\n#part(flute)[ c1 ]", &Options::default()).unwrap().systems[0].spread.is_none());
        assert!(engrave(&src.replace("a4", "auto"), &Options::default()).unwrap().systems[0].spread.is_none());
    }

    /// The bars each system starts with.
    fn system_starts(set: &str, music: &str) -> Vec<i32> {
        let out = engrave(&format!("{set}\n#meter(4/4)\n#part(cello)[ {music} |. ]\n"), &Options::default()).unwrap();
        out.systems.iter().map(|s| s.measures.0).collect()
    }

    /// A tie over a system break is drawn on both systems, written with `~`
    /// or made from a note that crosses the barline: the note it goes to has
    /// no accidental, so without its end it would look like another note.
    #[test]
    fn ties_over_a_system_break_have_two_halves() {
        let ties = |music: &str| -> Vec<usize> {
            let out = engrave(&format!("#meter(4/4)\n#part(violin)[ {music} |. ]\n"), &Options::default()).unwrap();
            out.systems.iter().map(|s| s.links.iter().filter(|l| matches!(l.what, render::Drawn::Tie)).count()).collect()
        };
        assert_eq!(ties("g2 fs~ break | fs g"), [1, 1]);
        assert_eq!(ties("g2. fs2 g4 g2 break | g1"), ties("g2. fs4~ | fs g4 g2 break | g1"));
        assert_eq!(ties("<d fs~>1 break | <d fs>"), [1, 1]);
        assert_eq!(ties("g2 fs break | fs g"), [0, 0]);
    }

    /// Accidentals and beams widen the spacing evenly only where there is
    /// room: it does not leave each bar alone on a system.
    #[test]
    fn dense_bars_share_a_system() {
        let bars = ["c16 ds e f g as b c d c b a g fs e d"; 6].join(" | ");
        assert_eq!(system_starts("#set page(width: 190mm)", &bars), [1, 3, 5]);
        // A little too narrow for two: the spacing gives way, if it may.
        assert_eq!(system_starts("#set page(width: 150mm)", &bars), [1, 2, 4, 6]);
        assert_eq!(system_starts("#set page(width: 150mm) #set spacing(min-stretch: 1)", &bars), [1, 2, 3, 4, 5, 6]);
        // Systems that are not sparse stay at the normal spacing.
        let bars = ["c8 d e f g a b c"; 12].join(" | ");
        assert_eq!(system_starts("#set page(width: 195mm)", &bars), system_starts("#set page(width: 195mm) #set spacing(min-stretch: 1)", &bars));
    }

    #[test]
    fn long_bars_are_divided_at_beats() {
        let run = "c32 d e f g a b c b a g f e d c b ".repeat(4);
        let src = format!("#set page(width: 178mm)\n#meter(8/4)\n#part(flute)[ {run} ]\n");
        let out = engrave(&src, &Options::default()).unwrap();
        assert_eq!(out.systems.len(), 2, "one bar, on two systems");
        assert!(out.systems[1].texts.iter().any(|t| t.text == "(1)"));
        let off = engrave(&format!("#set layout(split-long-bars: false)\n{src}"), &Options::default()).unwrap();
        assert_eq!(off.systems.len(), 1);
    }

    #[test]
    fn template_only_at_the_top() {
        let msgs = |src: &str| check(src).into_iter().filter(|d| d.is_error()).map(|d| d.message).collect::<Vec<_>>();
        assert_eq!(msgs("#set part(layout: (template: \"parts\"))\n#part(fl)[ c1 ]"), vec!["the template cannot be set in `#set score(…)` or `#set part(…)`"]);
        assert_eq!(msgs("#movement(a)[ #set layout(template: \"parts\")\n#part(fl)[ c1 ] ]"), vec!["the template cannot be set in a movement"]);
        assert_eq!(msgs("#set layout(template: \"leadsheet\")\n#part(fl)[ c1 ]"), vec!["there is no template `leadsheet`"]);
        assert!(msgs("#set layout(template: \"lead-sheet\", bars-per-system: 4)\n#part(fl)[ c1 ]").is_empty());
    }
}

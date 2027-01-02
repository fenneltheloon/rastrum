//! Incremental compilation.
//!
//! Rastrum compiles a score in four phases, like Typst:
//!
//! 1. **Parse**: the project's files become a [`Document`].
//! 2. **Evaluate**: the document, the options and the style become a
//!    [`Score`](crate::model::Score): parts, staves, voices and events.
//! 3. **Layout**: the score is spaced, broken into systems and drawn.
//! 4. **Export**: the host (the CLI or Typst) places the systems on pages.
//!
//! Each phase is memoized with [comemo], the framework Typst is built on, so
//! a recompile after an edit only redoes the work the edit affects:
//!
//! - [`parse`] is memoized on the files it actually reads, through the tracked
//!   [`World`]. Asking for part labels, movement titles and the engraving of
//!   one project parses it once.
//! - [`engrave`] is memoized on the world and the options. Engraving the same
//!   project with the same options again (the full score after a part score,
//!   or a Typst document that shows one score twice) costs nothing.
//! - The score is built part by part (see [`model::build`](crate::model::build)),
//!   each part memoized on its own music, the style and what all parts share.
//!   Unlike the layout it holds source positions, so its key counts them; an
//!   edit in one part leaves the positions in the others as they are (see
//!   [`source`](crate::source)). Editing one part builds that part again; a
//!   comment above the parts builds nothing.
//! - Layout is memoized per movement on the *content* of its input (the
//!   score's music, the style, the page and the options), ignoring source
//!   positions. Editing one movement of a work lays out only that movement
//!   again; an edit that does not change the music (a comment, spacing in the
//!   source, a diagnostic-only change) lays out nothing.
//! - Within a movement that is laid out again, drawing is memoized per system
//!   (`system`), on the content of the slice of the score that the system
//!   shows (see `layout::slice`) and on the measured text extents it asked
//!   for. An edit to a note draws only the systems whose slice it is in.
//! - What the first two phases make is kept as a draft. The [`outline`] that
//!   lists the texts to measure comes from it, before anything is laid out,
//!   and so does the engraving with their measured extents (see
//!   [`crate::measure`]). So the two together do each phase once.
//!
//! A movement that is reused does not look its systems up, so they age while
//! only other things change. Once [`evict`] has dropped them, the next edit to
//! the music of that movement draws all of its systems again, once.
//!
//! The caches are global, shared with Typst's own (the two use the same
//! comemo), and live until [`evict`] drops entries that went unused. A long
//! running host (watch mode, a preview server, a Typst plugin instance) calls
//! [`evict`] after each compilation.

use std::fmt::{self, Debug, Write as _};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use comemo::{Track, Tracked};

use crate::ast::Document;
use crate::diagnostic::Diagnostic;
use crate::draft::{Draft, Finish};
use crate::measure::Extents;
use crate::render::{Output, PageOut, SystemOut};
use crate::source::{Loader, Sources};
use crate::style::Style;
use crate::Options;

/// Where a compilation gets its files: the main file and the files it
/// includes. Every read goes through comemo's tracking, so memoized results
/// are reused only while the files they read are unchanged.
#[comemo::track]
pub trait World {
    /// The main file's text.
    fn main(&self) -> String;
    /// An included file, by its path relative to the main file's folder.
    fn load(&self, path: &str) -> Result<String, String>;
}

/// A [`World`] from the main file's text and a [`Loader`] for includes.
pub struct SourceWorld<'a> {
    pub main: &'a str,
    pub loader: Loader<'a>,
}

impl World for SourceWorld<'_> {
    fn main(&self) -> String {
        self.main.to_string()
    }
    fn load(&self, path: &str) -> Result<String, String> {
        (self.loader)(path)
    }
}

/// The result of the parse phase.
#[derive(Clone, Debug)]
pub struct Parsed {
    pub doc: Document,
    pub diags: Vec<Diagnostic>,
    pub sources: Sources,
    /// Includes the world could not load, in the order they were asked for.
    pub failed_loads: Vec<String>,
}

/// Parse a project (phase 1). Memoized on the files it reads.
pub fn parse(world: &dyn World) -> Arc<Parsed> {
    parse_tracked(world.track())
}

#[comemo::memoize]
fn parse_tracked(world: Tracked<dyn World + '_>) -> Arc<Parsed> {
    let main = world.main();
    let failed = std::cell::RefCell::new(vec![]);
    let loader = |p: &str| {
        let r = world.load(p);
        if r.is_err() {
            failed.borrow_mut().push(p.to_string());
        }
        r
    };
    let (doc, diags, sources) = crate::parser::parse_project(&main, &loader);
    Arc::new(Parsed { doc, diags, sources, failed_loads: failed.into_inner() })
}

/// Engrave a project: parse, evaluate and lay out (phases 1 to 3). Memoized
/// on the files it reads and on the options.
pub fn engrave(world: &dyn World, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    engrave_tracked(world.track(), opts)
}

#[comemo::memoize]
fn engrave_tracked(world: Tracked<dyn World + '_>, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    let draft = draft(world, opts)?;
    Ok(draft.output(Some(Finish { sources: &parse_tracked(world).sources, extents: &opts.text_extents })))
}

/// The outline of an engraving (see [`crate::outline_project`]): phases 1 and
/// 2, which [`engrave`] then does not do again.
pub fn outline(world: &dyn World, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    Ok(draft(world.track(), opts)?.output(None))
}

/// Parse and evaluate a project. The measured extents play no part in it.
fn draft(world: Tracked<dyn World + '_>, opts: &Options) -> Result<Arc<Draft>, Vec<Diagnostic>> {
    if opts.text_extents.is_empty() {
        return draft_tracked(world, opts);
    }
    draft_tracked(world, &Options { text_extents: Default::default(), ..opts.clone() })
}

#[comemo::memoize]
fn draft_tracked(world: Tracked<dyn World + '_>, opts: &Options) -> Result<Arc<Draft>, Vec<Diagnostic>> {
    Draft::new(&parse_tracked(world), opts).map(Arc::new)
}

/// Lay out one score (phase 3), memoized on its content: the music, style,
/// page and options, but not where in the source the music was written, so
/// edits elsewhere in the project (another movement, a comment) reuse it.
pub fn layout(score: &crate::model::Built, style: &Style, page: &PageOut, opts: &Options) -> Output {
    if bypassed() {
        return crate::measure::with_extents(&opts.text_extents, || crate::layout::engrave(score, style, page, opts));
    }
    let key = hash128(&(score.content_hash(), content_hash(&(style, page, opts))));
    layout_memoized(Keyed { key, value: LayoutInput { score, style, page, opts } })
}

struct LayoutInput<'a> {
    score: &'a crate::model::Score,
    style: &'a Style,
    page: &'a PageOut,
    opts: &'a Options,
}

#[comemo::memoize]
fn layout_memoized(input: Keyed<LayoutInput<'_>>) -> Output {
    let i = input.value;
    #[cfg(test)]
    LAYOUTS.with(|n| n.set(n.get() + 1));
    crate::measure::with_extents(&i.opts.text_extents, || crate::layout::engrave(i.score, i.style, i.page, i.opts))
}

/// Draw one system of a layout, memoized on `key`, the hash of all it is
/// drawn from, and on the measured extents it asks for.
///
/// The extents are tracked by comemo rather than hashed into the key: they
/// are those of a whole movement, and a text measured again in one system
/// must not draw the others anew. The engraver looks them up through a
/// thread-local, so the lookups are noted while it draws and made again
/// through the tracked map, which is how comemo learns of them.
pub(crate) fn system(key: u128, draw: impl FnOnce() -> SystemOut) -> SystemOut {
    let extents = crate::measure::current();
    let out = system_memoized(Keyed { key, value: Box::new(draw) }, extents.track());
    SystemOut::clone(&out)
}

#[comemo::memoize]
fn system_memoized(draw: Keyed<Box<dyn FnOnce() -> SystemOut + '_>>, extents: Tracked<Extents>) -> Arc<SystemOut> {
    #[cfg(test)]
    SYSTEMS.with(|n| n.set(n.get() + 1));
    let (out, asked) = crate::measure::noting_lookups(draw.value);
    for text in asked {
        extents.get(text);
    }
    Arc::new(out)
}

/// A value whose hash is given rather than computed: comemo hashes it in
/// O(1). The key must change whenever the value's meaning does.
pub(crate) struct Keyed<T> {
    pub key: u128,
    pub value: T,
}

impl<T> Hash for Keyed<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

/// Drop cached results that went unused for `max_age` compilations, from
/// Rastrum's caches and Typst's alike. Hosts that compile repeatedly call this
/// after each compilation; Typst's own CLI uses 10.
pub fn evict(max_age: usize) {
    comemo::evict(max_age);
}

/// Whether to compile without the caches of the model and the layout.
pub(crate) fn bypassed() -> bool {
    BYPASS.with(|b| b.get())
}

/// Count a part read into the model.
#[cfg(test)]
pub(crate) fn count_part() {
    PARTS.with(|n| n.set(n.get() + 1));
}

thread_local! {
    /// Set while hashing with source positions ([`hash128_with_spans`]).
    static HASH_SPANS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set to compile without the model and layout caches (tests compare
    /// against it).
    static BYPASS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Layouts actually computed on this thread (tests).
    #[cfg(test)]
    static LAYOUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Systems actually drawn on this thread (tests).
    #[cfg(test)]
    static SYSTEMS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Parts actually read into the model on this thread (tests).
    #[cfg(test)]
    static PARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A 128-bit SipHash of a value. Source [`Span`](crate::ast::Span)s hash as
/// nothing, so for the score this is a hash of the music, not of where it
/// was written.
pub fn hash128<T: Hash + ?Sized>(value: &T) -> u128 {
    use siphasher::sip128::Hasher128;
    let mut h = siphasher::sip128::SipHasher13::new();
    value.hash(&mut h);
    h.finish128().as_u128()
}

/// As [`hash128`], but source positions count: for the caches of values that
/// hold them. An edit elsewhere leaves most of them as they are (see
/// [`crate::source`]).
pub fn hash128_with_spans<T: Hash + ?Sized>(value: &T) -> u128 {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            HASH_SPANS.with(|h| h.set(self.0));
        }
    }
    let _restore = Restore(HASH_SPANS.with(|h| h.replace(true)));
    hash128(value)
}

/// Hash a span: as nothing, except in [`hash128_with_spans`].
pub(crate) fn hash_span<H: Hasher>(span: &crate::ast::Span, state: &mut H) {
    if HASH_SPANS.with(|h| h.get()) {
        state.write_usize(span.start);
        state.write_usize(span.end);
    }
}

/// A 128-bit hash of a value's `Debug` form, for values that hold floats or
/// JSON and so have no `Hash` (the style, the page, the options). The form is
/// streamed into the hasher without building the string. Every field counts,
/// so a field added later is covered without further work.
pub fn content_hash<T: Debug + ?Sized>(value: &T) -> u128 {
    use siphasher::sip128::Hasher128;
    struct W(siphasher::sip128::SipHasher13);
    impl fmt::Write for W {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut w = W(siphasher::sip128::SipHasher13::new());
    let _ = write!(w, "{value:?}");
    w.0.finish128().as_u128()
}

impl Hash for Options {
    fn hash<H: Hasher>(&self, state: &mut H) {
        content_hash(self).hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Counting<'a> {
        main: String,
        files: Vec<(&'a str, &'a str)>,
        loads: &'a Cell<usize>,
    }

    impl World for Counting<'_> {
        fn main(&self) -> String {
            self.main.clone()
        }
        fn load(&self, path: &str) -> Result<String, String> {
            self.loads.set(self.loads.get() + 1);
            self.files.iter().find(|(p, _)| *p == path).map(|(_, t)| t.to_string()).ok_or_else(|| "missing".into())
        }
    }

    #[test]
    fn hash_ignores_spans() {
        use crate::ast::Span;
        let a = (Span { start: 1, end: 4 }, "x");
        let b = (Span { start: 90, end: 93 }, "x");
        assert_eq!(hash128(&a), hash128(&b));
        assert_ne!(hash128(&a), hash128(&(Span { start: 1, end: 4 }, "y")));
    }

    #[test]
    fn engrave_is_memoized_and_matches_a_fresh_engraving() {
        let src = "#part(violin)[ c'4 d e f | g1 |. ]";
        let loads = Cell::new(0);
        let w = Counting { main: src.into(), files: vec![], loads: &loads };
        let a = engrave(&w, &Options::default()).unwrap();
        let b = engrave(&w, &Options::default()).unwrap();
        let fresh = crate::engrave(src, &Options::default()).unwrap();
        assert_eq!(a.systems[0].svg, b.systems[0].svg);
        assert_eq!(a.systems[0].svg, fresh.systems[0].svg);
    }

    #[test]
    fn edits_reuse_unchanged_movements() {
        let mvt = |n: &str, notes: &str| format!("#movement({n})[ #part(violin)[ {notes} |. ] ]\n");
        let one = format!("{}{}", mvt("I", "c'4 d e f | g1"), mvt("II", "e'2 d | c1"));
        let two = format!("// a comment that moves every span\n{}{}", mvt("I", "c'4 d e f | g1"), mvt("II", "e'2 f | c1"));
        let a = crate::engrave(&one, &Options::default()).unwrap();
        let before = LAYOUTS.with(|n| n.get());
        let b = crate::engrave(&two, &Options::default()).unwrap();
        assert_eq!(LAYOUTS.with(|n| n.get()) - before, 1, "only the edited movement is laid out again");
        let fresh = fresh(&two, &Options::default(), &crate::source::no_loader).unwrap();
        // The first movement is unchanged, the second is new; both match a
        // compilation without any cache.
        assert_eq!(a.systems[0].svg, b.systems[0].svg);
        assert_ne!(a.systems[1].svg, b.systems[1].svg);
        assert_eq!(b.systems.iter().map(|s| &s.svg).collect::<Vec<_>>(), fresh.systems.iter().map(|s| &s.svg).collect::<Vec<_>>());
    }

    /// Engrave without any cache, each system drawn out of the whole score.
    fn fresh(src: &str, opts: &Options, loader: Loader) -> Result<Output, Vec<Diagnostic>> {
        BYPASS.with(|x| x.set(true));
        let (doc, diags, sources) = crate::parser::parse_project(src, loader);
        let parsed = Parsed { doc, diags, sources, failed_loads: vec![] };
        let estimates = Options { text_extents: Default::default(), ..opts.clone() };
        let out = Draft::new(&parsed, &estimates).map(|d| d.output(Some(Finish { sources: &parsed.sources, extents: &opts.text_extents })));
        BYPASS.with(|x| x.set(false));
        out
    }

    /// Everything about the systems of an engraving: the drawing, the texts
    /// and what they link to.
    fn systems(out: &Output) -> Vec<String> {
        out.systems.iter().map(|s| format!("{s:?}")).collect()
    }

    /// Engrave and compare with an engraving without caches. Returns the
    /// output and how many systems were drawn for it.
    fn checked(src: &str, opts: &Options) -> (Output, usize) {
        let before = SYSTEMS.with(|n| n.get());
        let out = crate::engrave(src, opts).unwrap_or_else(|d| panic!("{src}\n{d:?}"));
        let drawn = SYSTEMS.with(|n| n.get()) - before;
        let whole = fresh(src, opts, &crate::source::no_loader).unwrap();
        assert_eq!(out.systems.len(), whole.systems.len());
        for (i, (a, b)) in systems(&out).iter().zip(systems(&whole)).enumerate() {
            assert!(*a == b, "system {} is not drawn as in the whole score, with {:?}:\n{src}", i + 1, opts.width);
        }
        (out, drawn)
    }

    fn width(w: f64) -> Options {
        Options { width: Some(w), ..Default::default() }
    }

    /// Music whose marks go over many bars and so over system breaks.
    const LONG: &str = r##"#global[ s1*2 #tempo(4=80)[Lento] s1*3 #mark s1*4 #key(d, major) s1*3 #markup[poco] s1 ]
#chords[ C s1 C/E s1 C/G s1 F s1 G s1 G/B s1 Am s1 F s1 G s1 C s1 C/E s1 F s1 C s1 ]
#part(flute)[
  #count[ c'4( d e f | g a b c | d c b a | g f e d) ] |
  #line(dashed, text: "rit.", end-text: "a tempo")[ c4-< d e f | g a b c | d-f c b a ] | g1~ |
  g1 | #tuplet(3)[ c8 d e ] f4( g8 a b c) | #cresc(poco: middle) [ d,4 e f g | a b c d | e1 ] | c1 |.
  #lyrics[ la la la la | la la la la | la __ | la la- la ]
]
#part(guitar)[
  #tab(show: both)
  #palm-mute[ e8 e e e e e e e | e e e e e e e e | e e e e e e e e ] | 8v2 4 #bend 10v2 #bend 8v2 r |
  (5v3 7v3 5v3 7v3 | 5v3 7v3) 5v3 #slide 9v3 | 9v3 1~ | 9v3 1 |
  e4 e e e | e e e e | e e e e | e e e e | e1 |.
]
#part(piano)[
  #staff[ #voices[ c''1~ | c1 | d2( e | f1 | g2) f ][ c,4 d e f | e d c d | r1 | r2 c4 d | e1 ] | c4 d e f | g1 | a | b | c4 b a g | f1 | e | d |. ]
  #staff[ #clef(bass) c,1 | d | #clef(treble) c'' | d | e | #clef(bass) c,, | d | e | f | g | a | b | c |. ]
]
"##;

    /// The same with texts beside and along the spanners.
    const TEXTS: &str = r##"#part(violin)[
  #line(dashed@)[ c'4 d e f | g a b c | d c b a | g f e d | c1 ] | #vibrato(wide@)[ c4 d e f | g a b c | d1 | c ] |
  c4-p #dynamic(dashed@)[<] d e f | g a b c | d1 | c1 | c-f | c4 #cresc(solid@) d e f | g a b c | d1 | c1 | c-f |
  #sul(g@)[ c,4 d e f | g a b c | c1 | c ] | #ottava(1@) c'4 d e f | g a b c | c1 | c | #ottava(0) c,1 | c-! |
  c4 #dynamic(text-position: inline@)[>] d e f | g a b c | d1 | c1 | c | #dynamic(before: "più", after: "dolce")[pp] c |.
]
#part(viola)[
  #slur(height: 2@)[ c'4 d e f | g a b c | d c b a | g f e d ] | c4 #ped(dy: 0@) d e f | g a b c | c1 | c4 #pedup(after: "x") d e f | c4 #slide(wavy@) g2. | #count(2@)[ c1 | c | c | c ] |
  <c e g>4 #vline(wavy@) d e f |: #volta(1@) g a b c | c1 :| #volta(2) c1 | c | c | c | c |.
]
#part(guitar)[ #palm-mute(hide: false@)[ e8 e e e e e e e | e e e e e e e e | e1 | e | e | e ] | e1 |. ]
"##;

    #[test]
    fn systems_are_drawn_from_their_slice_as_from_the_whole_score() {
        for w in [30.0, 45.0, 70.0] {
            let (out, _) = checked(&TEXTS.replace("@", r##", before: "b", after: [_a_], along: (20%: "m", 70%: [*n*])"##), &width(w));
            assert!(out.systems.iter().flat_map(|s| &s.texts).filter(|t| t.text == "*n*").count() >= 8);
        }
        for w in [30.0, 45.0, 70.0, 120.0] {
            let (out, _) = checked(LONG, &width(w));
            assert!(w > 100.0 || out.systems.len() > 3);
        }
    }

    #[test]
    fn chord_lines_are_drawn_from_slices_as_from_the_whole_score() {
        let music = r##"#chords[ C s1*4 Am s1*4 F s1*4 G s1*4 ]
#part(horn)[ c'4 d e f | g f e d | c1 | d | e | f | #cue(@guitar)[ R | R | R ] | c4 d e f | g1 | f | e | d | c | c |. ]
#part(guitar)[ #tab(show: notation) c4 d e f | g a b c | d1 | e | f | g | a | b | c | d | e | f | g | a | b | c |. ]"##;
        for set in ["", "system: none", "system: (@guitar)", "system: (@horn), part-scores: none", "system: none, part-scores: all"] {
            let src = format!("#set chords({set})\n{music}");
            for part in [None, Some("horn"), Some("guitar")] {
                let (out, _) = checked(&src, &Options { part: part.map(String::from), ..width(45.0) });
                assert!(out.systems.len() > 2, "{set}");
            }
        }
    }

    #[test]
    fn numerals_and_figures_are_drawn_from_slices_as_from_the_whole_score() {
        let music = r##"#numerals[ C: I 1*2 V6/5 1*2 vi|G: ii 1*4 V7 1*4 I 1*4 ]
#figured-bass[ 1*2 | <6 5>1 | <- ->1 | <7 #>1*2 | <- ->1*2 | <4>2 <3>2 | <->1 | 1*6 ]
#part(violin)[ c''1 | d | e | f | g | a | b | c | d | e | f | g | a | b | c | c |. ]
#part(cello)[ c1 #figures[6 4] | c #numeral[V] | c | c | #figured-bass[ <9>1 | <->1 | <->1 | <->1 ] c | c | c | c | c | c | c | c | c | c | c | c |. ]"##;
        for set in ["", "#set numerals(system: parts)\n#set figured-bass(system: groups)", "#set numerals(system: (@violin))\n#set figured-bass(system: none, part-scores: all)"] {
            let src = format!("{set}\n{music}");
            for part in [None, Some("violin"), Some("cello")] {
                let (out, _) = checked(&src, &Options { part: part.map(String::from), ..width(45.0) });
                assert!(out.systems.len() > 2, "{set}");
            }
        }
    }

    #[test]
    fn examples_are_drawn_from_slices_as_from_the_whole_score() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut count = 0;
        for f in ["band", "chorale", "condensed", "features", "leadsheet", "minuet", "orchestra", "polymeter", "world", "passacaglia/score", "project/score", "suite/score"] {
            let path = root.join(format!("{f}.ras"));
            // The published crate has no examples beside it.
            let Ok(src) = std::fs::read_to_string(&path) else { continue };
            let load = |p: &str| std::fs::read_to_string(path.with_file_name(p)).map_err(|e| e.to_string());
            for opts in [Options::default(), width(50.0)] {
                let out = crate::engrave_project(&src, &load, &opts).unwrap();
                assert!(systems(&out) == systems(&fresh(&src, &opts, &load).unwrap()), "{f}");
                count += out.systems.len();
            }
        }
        assert!(count == 0 || count > 50, "{count}");
    }

    #[test]
    fn an_edit_draws_only_the_systems_it_changes() {
        let score = |bar3: &str, bar9: &str| {
            let bars = |b: &str| (1..=16).map(|n| if n == 3 { bar3 } else if n == 9 { bar9 } else { b }).collect::<Vec<_>>().join(" | ");
            format!("#set layout(bars-per-system: 2)\n#part(violin)[ {} |. ]\n#part(cello)[ {} |. ]", bars("c'4 d c, d"), "c,1 | ".repeat(15) + "c1")
        };
        let opts = width(80.0);
        let (first, drawn) = checked(&score("c'4 d c, d", "c'4 d c, d"), &opts);
        assert_eq!((first.systems.len(), drawn), (8, 8));
        // A pitch, then more notes than before: the events after them move on
        // in the voice, but the later systems are the same.
        assert_eq!(checked(&score("c'4 e c, d", "c'4 d c, d"), &opts).1, 1);
        let (out, drawn) = checked(&score("c'4 d8 e c,4 d", "c'4 d c, d"), &opts);
        assert_eq!(drawn, 1);
        // What is reused links to where the music is written now.
        let src = score("c'4 d8 e c,4 d", "c'4 d c, d");
        let notes: Vec<&str> = out.systems[7].links.iter().filter(|l| l.what == crate::render::Drawn::Event && l.staff == 0).map(|l| &src[l.start..l.end]).collect();
        assert_eq!(notes, ["c'4", "d", "c,", "d", "c'4", "d", "c,", "d"]);
        // Back to what was there before: nothing to draw.
        assert_eq!(checked(&score("c'4 e c, d", "c'4 d c, d"), &opts).1, 0);
        // The note a system starts with is also in the slice before, whose
        // ties, slides and bends may go to it.
        assert_eq!(checked(&score("g4 d' c, d", "c'4 d c, d"), &opts).1, 2);
        // A slur to the next system is in both.
        assert_eq!(checked(&score("c'4 d c, d", "c'4 d c, d").replacen("c, d | c'4 d", "c,( d | c'4) d", 2).replacen("c,( d | c'4) d", "c, d | c'4 d", 1), &opts).1, 2);
    }

    #[test]
    fn edits_anywhere_match_a_fresh_engraving() {
        // Take out and change notes all through the music, with the caches
        // warm from the versions before.
        let mut at = 0;
        while let Some(i) = LONG[at..].find(" e ").map(|i| at + i) {
            for new in [" f ", " e-p ", " r "] {
                let src = format!("{}{new}{}", &LONG[..i], &LONG[i + 3..]);
                if fresh(&src, &width(45.0), &crate::source::no_loader).is_ok() {
                    checked(&src, &width(45.0));
                }
            }
            at = i + 40;
        }
    }

    #[test]
    fn a_measured_text_draws_only_its_system() {
        let src = "#set layout(bars-per-system: 1)\n#part(violin)[ b4^#markup[*one*] b^\"x\" b b | b1 | b4^#markup[*two*] b^\"y\" b b |. ]";
        let texts = crate::measure::text_requests(&crate::engrave(src, &width(80.0)).unwrap(), false).texts;
        let key = |t: &str| texts.iter().find(|r| r.text == t).unwrap().key.clone();
        let sized = |one: f64, two: f64| {
            let e = |w: f64| crate::measure::Extent::line(w, 2.0);
            Options { text_extents: [(key("*one*"), e(one)), (key("*two*"), e(two))].into(), ..width(80.0) }
        };
        // Both systems with a measured text; the one without is reused.
        assert_eq!(checked(src, &sized(30.0, 30.0)).1, 2);
        let (a, drawn) = checked(src, &sized(2.0, 30.0));
        assert_eq!(drawn, 1);
        let (b, drawn) = checked(src, &sized(2.0, 31.0));
        assert_eq!((drawn, &a.systems[0].svg), (1, &b.systems[0].svg));
    }

    #[test]
    fn measuring_texts_and_engraving_do_each_phase_once() {
        let music = "#part(violin)[ b4^#markup[*one*] b^\"x\" b b | b1 | #ossia[ b4^#markup[*two*] b b b ] b4 b b b |. ]";
        let long = "#part(violin)[ b4^#markup[*one*] b^\"x\" b b b b b b b b b b b b b b |. ]";
        for (src, opts, spaced) in [
            (format!("#set layout(bars-per-system: 1)\n{music}"), width(80.0), 1),
            (format!("#movement[ {music} ]\n#movement[ {} ]", music.replacen("b1 |", "b2 b |", 1)), width(80.0), 2),
            // A bar too wide for a system, which the spacing finds, is spaced
            // again in parts; only those are drawn.
            (format!("#meter(16/4)\n#set layout(split-long-bars: true)\n{long}"), Options { part: Some("violin".into()), ..width(30.0) }, 2),
        ] {
            let (layouts, drawn, parts) = (LAYOUTS.with(|n| n.get()), SYSTEMS.with(|n| n.get()), PARTS.with(|n| n.get()));
            let outline = crate::outline_project(&src, &crate::source::no_loader, &opts).unwrap();
            assert_eq!((LAYOUTS.with(|n| n.get()), SYSTEMS.with(|n| n.get())), (layouts, drawn), "only the score is needed to list the texts");
            let texts = crate::measure::text_requests(&outline, false).texts;
            assert!(!texts.is_empty(), "{src}");
            let read = PARTS.with(|n| n.get());
            assert!(read > parts);
            let sized = Options { text_extents: texts.iter().map(|t| (t.key.clone(), crate::measure::Extent::line(25.0, 4.0))).collect(), ..opts };
            let out = crate::engrave(&src, &sized).unwrap();
            assert!(out.systems.len() > 1, "{src}");
            assert_eq!((LAYOUTS.with(|n| n.get()) - layouts, SYSTEMS.with(|n| n.get()) - drawn), (spaced, out.systems.len()), "{src}");
            assert!(out.systems[0].texts.iter().any(|t| t.markup));
            assert_eq!(PARTS.with(|n| n.get()), read, "{src}");
            let fresh = fresh(&src, &sized, &crate::source::no_loader).unwrap();
            assert_eq!(systems(&out), systems(&fresh));
        }
    }

    #[test]
    fn every_text_drawn_is_listed_before_the_layout() {
        // (That the layout looks up no others is checked wherever a test
        // engraves: see `measure::checking_lookups`.)
        let src = r##"#set cresc(form: text)
#global[ #tempo(4=60, parens: true)[Lento] #mark s1*4 #markup[_poco_] s1_"below" s1*6 ]
#part(violin)[ #cresc [ c'4^#markup[*arco*] d e f | g a b c | d1 ] | #line(text: "rit.", end-text: "a tempo")[ c4 d e f | g a b c ] | #sul(G)[ c4 d e f | g a b c ] | #ossia[ c4^"x" d e f ] c4 d e f | c1 | c | c |. ]"##;
        for w in [25.0, 50.0, 200.0] {
            let keys = |out: &Output| crate::measure::text_requests(out, true).texts.into_iter().map(|t| t.key).collect::<std::collections::BTreeSet<_>>();
            let listed = keys(&crate::outline_project(&src, &crate::source::no_loader, &width(w)).unwrap());
            let out = crate::engrave(&src, &width(w)).unwrap_or_else(|d| panic!("{d:?}"));
            assert!(w > 100.0 || out.systems.iter().flat_map(|s| &s.texts).any(|t| t.text == "(cresc.)"));
            assert!(keys(&out).is_subset(&listed), "{w}");
        }
    }

    #[test]
    fn the_spacing_makes_room_for_measured_texts() {
        // The warning of an instrument change fits in its bar.
        let src = "#show instrument-change: set text(tracking: 1pt)\n#show markup: set text(tracking: 1pt)\n#part(flute)[ c'4 d e f | R*4 | #instrument-change(piccolo) c'4 d e f |. ]";
        let texts = crate::measure::text_requests(&crate::outline_project(src, &crate::source::no_loader, &width(200.0)).unwrap(), false).texts;
        let sized = |w: f64| Options { text_extents: texts.iter().map(|t| (t.key.clone(), crate::measure::Extent::line(w, 2.0))).collect(), ..width(200.0) };
        let (narrow, _) = checked(src, &sized(1.0));
        let (wide, _) = checked(src, &sized(60.0));
        assert_ne!(narrow.systems[0].svg, wide.systems[0].svg);
    }

    #[test]
    fn edits_reuse_the_other_parts() {
        // Range warnings, a cue, a rehearsal mark and a transposing part, so
        // that what the parts bring to the score is there too.
        let score = |head: &str, flute: &str, horn: &str| {
            format!("{head}#set cues(in-score: true)\n#key(d)\n#part(flute)[\n  {flute} | #mark f1 | d1 |.\n]\n#part(clarinet)[ c'''''4 d e f | #cue(@horn)[ R ] | c1 |. ]\n#part(horn)[ {horn} | g4 a b c | c1 |. ]\n")
        };
        let same = |src: &str| {
            let (a, b) = (crate::engrave(src, &Options::default()).unwrap(), fresh(src, &Options::default(), &crate::source::no_loader).unwrap());
            assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap(), "{src}");
            assert!(a.diagnostics.iter().any(|d| d.code == "W0004"));
        };
        let read = |src: &str| {
            let before = PARTS.with(|n| n.get());
            crate::engrave(src, &Options::default()).unwrap();
            PARTS.with(|n| n.get()) - before
        };
        let first = score("", "c4 d e f", "R");
        assert_eq!(read(&first), 3, "the score its cue is taken from has the same parts");
        same(&first);
        // A comment above the parts moves them all, and changes none.
        let moved = score("// a comment\n", "c4 d e f", "R");
        assert_eq!(read(&moved), 0);
        same(&moved);
        // An edit in one part, a comment or a note, reads that part again.
        for (flute, horn) in [("c4 d /* here */ e f", "R"), ("c4 d e g", "R"), ("c4 d e f", "c1")] {
            let edited = score("", flute, horn);
            assert_eq!(read(&edited), 1, "{edited}");
            same(&edited);
        }
        // The other parts line up with the first one's meters.
        let longer = score("", "#meter(3/4) c4 d e", "R");
        assert_eq!(read(&longer), 3);
        same(&longer);
    }

    #[test]
    fn includes_are_tracked() {
        let loads = Cell::new(0);
        let main = "#include \"horn.ras\"".to_string();
        let w = Counting { main: main.clone(), files: vec![("horn.ras", "#part(horn)[ c'1 |. ]")], loads: &loads };
        let a = engrave(&w, &Options::default()).unwrap();
        let w2 = Counting { main, files: vec![("horn.ras", "#part(horn)[ g'1 |. ]")], loads: &loads };
        let b = engrave(&w2, &Options::default()).unwrap();
        assert_ne!(a.systems[0].svg, b.systems[0].svg, "a changed include is seen");
    }
}

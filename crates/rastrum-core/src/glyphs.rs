//! SMuFL glyph data: Bravura's, extracted at build time, or another SMuFL
//! font's, loaded at run time from the font file and its metadata.
//!
//! Coordinates are in staff spaces. Paths use SVG orientation (y down);
//! bounding boxes and anchors keep SMuFL orientation (y up), as in the metadata.
//!
//! The engine draws with the *current* music font of the thread, which
//! [`with_font`] sets for the length of one engraving. Hosts load a font with
//! [`load`] and pass its [`MusicFont::key`] in `Options::music_font`; a glyph
//! the font lacks is drawn from Bravura.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Mutex;

include!("glyph_names.rs");

#[derive(Debug)]
pub struct GlyphData {
    pub name: &'static str,
    pub codepoint: u32,
    /// SVG path data, staff-space units, y down, origin at the glyph origin.
    pub path: &'static str,
    /// [sw_x, sw_y, ne_x, ne_y] in staff spaces, y up.
    pub bbox: [f64; 4],
    pub advance: f64,
    pub anchors: &'static [(&'static str, f64, f64)],
}

impl GlyphData {
    pub fn width(&self) -> f64 {
        self.bbox[2] - self.bbox[0]
    }
    /// Top of the glyph in y-down coordinates relative to its origin.
    pub fn top(&self) -> f64 {
        -self.bbox[3]
    }
    /// Bottom of the glyph in y-down coordinates relative to its origin.
    pub fn bottom(&self) -> f64 {
        -self.bbox[1]
    }
    /// Anchor in y-down coordinates.
    pub fn anchor(&self, name: &str) -> Option<(f64, f64)> {
        self.anchors.iter().find(|a| a.0 == name).map(|a| (a.1, -a.2))
    }
}

#[derive(Clone, Debug)]
pub struct EngravingDefaults {
    pub staff_line_thickness: f64,
    pub stem_thickness: f64,
    pub beam_thickness: f64,
    pub beam_spacing: f64,
    pub leger_line_thickness: f64,
    pub leger_line_extension: f64,
    pub slur_endpoint_thickness: f64,
    pub slur_midpoint_thickness: f64,
    pub tie_endpoint_thickness: f64,
    pub tie_midpoint_thickness: f64,
    pub thin_barline_thickness: f64,
    pub thick_barline_thickness: f64,
    pub barline_separation: f64,
    pub thin_thick_barline_separation: f64,
    pub repeat_barline_dot_separation: f64,
    pub bracket_thickness: f64,
    pub sub_bracket_thickness: f64,
    pub hairpin_thickness: f64,
    pub tuplet_bracket_thickness: f64,
    pub lyric_line_thickness: f64,
    pub repeat_ending_line_thickness: f64,
    pub octave_line_thickness: f64,
    pub text_enclosure_thickness: f64,
    pub dashed_barline_dash_length: f64,
    pub dashed_barline_gap_length: f64,
}

include!(concat!(env!("OUT_DIR"), "/glyph_table.rs"));

/// A SMuFL music font: the glyphs the engine draws, sorted by name.
#[derive(Debug)]
pub struct MusicFont {
    /// The font's name: its metadata's `fontName`, else its family name.
    pub name: &'static str,
    /// Identifies the loaded font (a hash of its files); `Options::music_font`.
    pub key: &'static str,
    pub glyphs: &'static [GlyphData],
    pub defaults: &'static EngravingDefaults,
    /// The style settings the font recommends values for in its metadata
    /// (`engravingDefaults`), which go under the score's own style
    /// (`music.use-font-defaults`). Empty for Bravura: Rastrum's defaults
    /// are made for it.
    pub recommended: &'static [(&'static str, f64)],
    /// Glyphs the font lacks, drawn from Bravura instead.
    pub missing: &'static [&'static str],
    /// False when the font came without its SMuFL metadata: bounding boxes
    /// and advances are measured from the outlines, and there are no anchors.
    pub has_metadata: bool,
    /// Pair kerning between dynamic letters, from the font's `kern` feature
    /// (GPOS) or `kern` table: (left, right, advance change in staff spaces).
    /// Only read for fonts loaded at run time; Bravura joins its letters
    /// with precomposed glyphs instead.
    pub dynamic_kerning: &'static [(&'static str, &'static str, f64)],
}

static BRAVURA: MusicFont = MusicFont { name: "Bravura", key: "bravura", glyphs: GLYPHS, defaults: &ENGRAVING_DEFAULTS, recommended: &[], missing: &[], has_metadata: true, dynamic_kerning: &[] };

thread_local! {
    static CURRENT: Cell<&'static MusicFont> = const { Cell::new(&BRAVURA) };
}

/// Loaded fonts by key. Fonts are loaded once per process and kept: a host
/// uses a handful at most.
static LOADED: Mutex<Option<HashMap<String, &'static MusicFont>>> = Mutex::new(None);

/// Bravura, the built-in music font.
pub fn bravura() -> &'static MusicFont {
    &BRAVURA
}

/// The music font glyphs are drawn from now.
pub fn current() -> &'static MusicFont {
    CURRENT.with(|c| c.get())
}

/// Run `f` with `font` as the current music font.
pub fn with_font<R>(font: &'static MusicFont, f: impl FnOnce() -> R) -> R {
    struct Restore(&'static MusicFont);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(CURRENT.with(|c| c.replace(font)));
    f()
}

/// A font loaded with [`load`], by its key; `bravura` is Bravura.
pub fn by_key(key: &str) -> Option<&'static MusicFont> {
    if key == BRAVURA.key {
        return Some(&BRAVURA);
    }
    LOADED.lock().ok()?.as_ref()?.get(key).copied()
}

/// True if a music font setting names Bravura (or is empty).
pub fn is_bravura(name: &str) -> bool {
    let n = name.trim();
    n.is_empty() || n.eq_ignore_ascii_case("bravura") || n.eq_ignore_ascii_case("default")
}

/// Look up a glyph by SMuFL name in the current font, falling back to
/// Bravura. Panics on unknown names: every name used by the engine is listed
/// in `glyph_names.rs` and checked by the test below.
pub fn glyph(name: &str) -> &'static GlyphData {
    try_glyph(name).unwrap_or_else(|| panic!("SMuFL glyph `{name}` was not extracted; add it to glyph_names.rs"))
}

/// True if the current font itself has the glyph (not through the Bravura
/// fallback).
pub fn has_own_glyph(name: &str) -> bool {
    current().glyphs.binary_search_by(|g| g.name.cmp(name)).is_ok()
}

/// The current font's kerning between two dynamic letters, in staff spaces
/// (negative moves the right letter closer).
pub fn dynamic_kerning(left: &str, right: &str) -> f64 {
    current().dynamic_kerning.iter().find(|k| k.0 == left && k.1 == right).map_or(0.0, |k| k.2)
}

pub fn try_glyph(name: &str) -> Option<&'static GlyphData> {
    let find = |gs: &'static [GlyphData]| gs.binary_search_by(|g| g.name.cmp(name)).ok().map(|i| &gs[i]);
    find(current().glyphs).or_else(|| find(GLYPHS))
}

/// The engraving defaults for what has no style setting of its own: the
/// current font's, or with `music.use-font-defaults` off, Bravura's.
pub fn defaults(style: &crate::Style) -> &'static EngravingDefaults {
    if style.music.use_font_defaults { current().defaults } else { BRAVURA.defaults }
}

/// Load a SMuFL font from its file (OpenType or TrueType; the first font of a
/// collection) and, if there is one, its metadata JSON
/// (`<name>_metadata.json`). Loading the same files again returns the same
/// font. Errors when the file is not a font or has no SMuFL glyphs.
pub fn load(font: &[u8], metadata: Option<&[u8]>) -> Result<&'static MusicFont, String> {
    load_instance(font, metadata, &[])
}

/// A variation axis value: `wght: 500` (an OpenType tag and a number).
pub type Variation = ([u8; 4], f32);

/// Read variation settings (`"wght: 500"`, `"opsz=20"`; several per entry,
/// separated by commas) as axis values.
pub fn parse_variations(entries: &[String]) -> Result<Vec<Variation>, String> {
    let mut out = vec![];
    for part in entries.iter().flat_map(|e| e.split(',')).map(str::trim).filter(|p| !p.is_empty()) {
        let (tag, value) = part.split_once([':', '=']).ok_or_else(|| format!("expected `tag: value` in the variation `{part}`, such as `wght: 500`"))?;
        let tag = tag.trim().trim_matches('"');
        if tag.len() != 4 || !tag.is_ascii() {
            return Err(format!("`{tag}` is not a variation axis: axes are four-letter OpenType tags such as `wght`, `wdth` or `opsz`"));
        }
        let value: f32 = value.trim().parse().map_err(|_| format!("the variation `{part}` needs a number"))?;
        let mut t = [0u8; 4];
        t.copy_from_slice(tag.as_bytes());
        out.retain(|(o, _): &Variation| *o != t);
        out.push((t, value));
    }
    Ok(out)
}

/// Load a SMuFL font as [`load`] does, at these axis values when it is a
/// variable font. Errors on an axis the font does not have.
pub fn load_instance(font: &[u8], metadata: Option<&[u8]>, variations: &[Variation]) -> Result<&'static MusicFont, String> {
    let bits: Vec<([u8; 4], u32)> = variations.iter().map(|(t, v)| (*t, v.to_bits())).collect();
    let key = format!("{:032x}", crate::incremental::hash128(&(font, metadata, &bits)));
    if let Some(f) = by_key(&key) {
        return Ok(f);
    }
    let loaded = parse(font, metadata, variations, &key)?;
    let leaked: &'static MusicFont = Box::leak(Box::new(loaded));
    let mut map = LOADED.lock().map_err(|_| "music font cache poisoned".to_string())?;
    Ok(*map.get_or_insert_with(HashMap::new).entry(key).or_insert(leaked))
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn parse(data: &[u8], metadata: Option<&[u8]>, variations: &[Variation], key: &str) -> Result<MusicFont, String> {
    let mut face = ttf_parser::Face::parse(data, 0).map_err(|e| format!("not a font file ({e})"))?;
    let axes: Vec<String> = face.variation_axes().into_iter().map(|a| format!("`{}` ({} to {}, default {})", tag_str(a.tag), a.min_value, a.max_value, a.def_value)).collect();
    for (tag, value) in variations {
        let t = ttf_parser::Tag::from_bytes(tag);
        let has_axis = face.variation_axes().into_iter().any(|a| a.tag == t);
        if !has_axis || face.set_variation(t, *value).is_none() {
            let name = String::from_utf8_lossy(tag).to_string();
            return Err(if axes.is_empty() {
                format!("the font is not a variable font, so it has no `{name}` axis")
            } else {
                format!("the font has no `{name}` axis; its axes are {}", axes.join(", "))
            });
        }
    }
    // Metadata describes the default instance: at other axis values, glyph
    // boxes and advances come from the instanced outlines.
    let instanced = variations.iter().any(|(t, v)| face.variation_axes().into_iter().any(|a| a.tag == ttf_parser::Tag::from_bytes(t) && a.def_value != *v));
    let meta: serde_json::Value = match metadata {
        Some(m) => serde_json::from_slice(m).map_err(|e| format!("the SMuFL metadata is not valid JSON: {e}"))?,
        None => serde_json::Value::Null,
    };
    let family = face
        .names()
        .into_iter()
        .filter(|n| n.is_unicode() && (n.name_id == ttf_parser::name_id::TYPOGRAPHIC_FAMILY || n.name_id == ttf_parser::name_id::FAMILY))
        .max_by_key(|n| n.name_id == ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
        .and_then(|n| n.to_string());
    let name = meta["fontName"].as_str().map(str::to_string).or(family).unwrap_or_else(|| "unnamed font".into());
    let sp = face.units_per_em() as f64 / 4.0; // one staff space = 1/4 em in SMuFL
    let mut glyphs = Vec::with_capacity(GLYPHS.len());
    let mut missing = vec![];
    for b in GLYPHS {
        let gid = char::from_u32(b.codepoint).and_then(|c| face.glyph_index(c));
        let Some(gid) = gid else {
            missing.push(b.name);
            continue;
        };
        let mut out = PathOut { s: String::new(), sp };
        face.outline_glyph(gid, &mut out);
        let bbox = &meta["glyphBBoxes"][b.name];
        let bbox = if bbox.is_object() && !instanced {
            let (sw, ne) = (pair(&bbox["bBoxSW"]), pair(&bbox["bBoxNE"]));
            [sw[0], sw[1], ne[0], ne[1]]
        } else if let Some(r) = face.glyph_bounding_box(gid) {
            [r3(r.x_min as f64 / sp), r3(r.y_min as f64 / sp), r3(r.x_max as f64 / sp), r3(r.y_max as f64 / sp)]
        } else {
            [0.0; 4]
        };
        let advance = meta["glyphAdvanceWidths"][b.name].as_f64().map(r3).filter(|_| !instanced).or_else(|| face.glyph_hor_advance(gid).map(|a| r3(a as f64 / sp))).unwrap_or(bbox[2]);
        let anchors: Vec<(&'static str, f64, f64)> = meta["glyphsWithAnchors"][b.name]
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, v)| {
                        let p = pair(v);
                        (GLYPHS.iter().flat_map(|g| g.anchors.iter()).find(|a| a.0 == k).map_or_else(|| leak(k.clone()), |a| a.0), p[0], p[1])
                    })
                    .collect()
            })
            .unwrap_or_default();
        glyphs.push(GlyphData { name: b.name, codepoint: b.codepoint, path: leak(out.s.trim().to_string()), bbox, advance, anchors: Box::leak(anchors.into_boxed_slice()) });
    }
    for core in ["noteheadBlack", "gClef"] {
        if missing.contains(&core) {
            let cp = GLYPHS.iter().find(|g| g.name == core).map_or(0, |g| g.codepoint);
            return Err(format!("`{name}` is not a SMuFL music font: it has no `{core}` glyph (U+{cp:04X})"));
        }
    }
    let defaults = engraving_defaults(&meta["engravingDefaults"]);
    let recommended = if is_bravura(&name) { vec![] } else { recommended(&meta["engravingDefaults"]) };
    let dynamic_kerning = read_dynamic_kerning(&face, sp);
    Ok(MusicFont {
        name: leak(name),
        key: leak(key.to_string()),
        glyphs: Box::leak(glyphs.into_boxed_slice()),
        defaults: Box::leak(Box::new(defaults)),
        recommended: Box::leak(recommended.into_boxed_slice()),
        missing: Box::leak(missing.into_boxed_slice()),
        has_metadata: meta.is_object(),
        dynamic_kerning: Box::leak(dynamic_kerning.into_boxed_slice()),
    })
}

/// The single dynamic letters, which a font may kern against each other.
pub const DYNAMIC_LETTERS: &[&str] = &["dynamicPiano", "dynamicMezzo", "dynamicForte", "dynamicRinforzando", "dynamicSforzando", "dynamicZ", "dynamicNiente"];

/// Kerning between every pair of dynamic letters the font kerns: GPOS pair
/// adjustments in the `kern` feature, else the legacy `kern` table.
fn read_dynamic_kerning(face: &ttf_parser::Face, sp: f64) -> Vec<(&'static str, &'static str, f64)> {
    let gid = |name: &str| GLYPHS.iter().find(|g| g.name == name).and_then(|g| char::from_u32(g.codepoint)).and_then(|c| face.glyph_index(c));
    let letters: Vec<(&'static str, ttf_parser::GlyphId)> = DYNAMIC_LETTERS.iter().filter_map(|n| Some((*n, gid(n)?))).collect();
    let mut out = vec![];
    for &(ln, l) in &letters {
        for &(rn, r) in &letters {
            if let Some(k) = gpos_kerning(face, l, r).or_else(|| kern_table(face, l, r)).filter(|k| *k != 0) {
                out.push((ln, rn, r3(k as f64 / sp)));
            }
        }
    }
    out
}

fn gpos_kerning(face: &ttf_parser::Face, l: ttf_parser::GlyphId, r: ttf_parser::GlyphId) -> Option<i16> {
    use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
    let gpos = face.tables().gpos?;
    let kern = ttf_parser::Tag::from_bytes(b"kern");
    for feature in gpos.features.into_iter().filter(|f| f.tag == kern) {
        for li in feature.lookup_indices {
            let Some(lookup) = gpos.lookups.get(li) else { continue };
            for sub in lookup.subtables.into_iter::<PositioningSubtable>() {
                let PositioningSubtable::Pair(pair) = sub else { continue };
                let Some(ci) = pair.coverage().get(l) else { continue };
                let found = match pair {
                    PairAdjustment::Format1 { sets, .. } => sets.get(ci).and_then(|s| s.get(r)),
                    PairAdjustment::Format2 { classes, matrix, .. } => matrix.get((classes.0.get(l), classes.1.get(r))),
                };
                if let Some((first, _)) = found {
                    return Some(first.x_advance);
                }
            }
        }
    }
    None
}

fn kern_table(face: &ttf_parser::Face, l: ttf_parser::GlyphId, r: ttf_parser::GlyphId) -> Option<i16> {
    face.tables().kern?.subtables.into_iter().filter(|s| s.horizontal && !s.variable && !s.has_cross_stream).find_map(|s| s.glyphs_kerning(l, r))
}

fn tag_str(t: ttf_parser::Tag) -> String {
    String::from_utf8_lossy(&t.to_bytes()).to_string()
}

/// A font's `engravingDefaults`, with Bravura's for any it leaves out.
fn engraving_defaults(v: &serde_json::Value) -> EngravingDefaults {
    let mut d = ENGRAVING_DEFAULTS.clone();
    macro_rules! read {
        ($($field:ident = $key:literal),* $(,)?) => {
            $( if let Some(x) = length(&v[$key]) { d.$field = x; } )*
        };
    }
    read!(
        staff_line_thickness = "staffLineThickness", stem_thickness = "stemThickness", beam_thickness = "beamThickness",
        beam_spacing = "beamSpacing", leger_line_thickness = "legerLineThickness", leger_line_extension = "legerLineExtension",
        slur_endpoint_thickness = "slurEndpointThickness", slur_midpoint_thickness = "slurMidpointThickness",
        tie_endpoint_thickness = "tieEndpointThickness", tie_midpoint_thickness = "tieMidpointThickness",
        thin_barline_thickness = "thinBarlineThickness", thick_barline_thickness = "thickBarlineThickness",
        barline_separation = "barlineSeparation", thin_thick_barline_separation = "thinThickBarlineSeparation",
        repeat_barline_dot_separation = "repeatBarlineDotSeparation", bracket_thickness = "bracketThickness",
        sub_bracket_thickness = "subBracketThickness", hairpin_thickness = "hairpinThickness",
        tuplet_bracket_thickness = "tupletBracketThickness", lyric_line_thickness = "lyricLineThickness",
        repeat_ending_line_thickness = "repeatEndingLineThickness", octave_line_thickness = "octaveLineThickness",
        text_enclosure_thickness = "textEnclosureThickness", dashed_barline_dash_length = "dashedBarlineDashLength",
        dashed_barline_gap_length = "dashedBarlineGapLength",
    );
    d
}

/// A length in a font's `engravingDefaults`; one that cannot be drawn counts
/// as left out.
fn length(v: &serde_json::Value) -> Option<f64> {
    v.as_f64().filter(|x| *x > 0.0)
}

/// The style settings that a font's `engravingDefaults` give values for.
const RECOMMENDED: &[(&str, &str)] = &[
    ("staffLineThickness", "staves.line-thickness"),
    ("legerLineThickness", "staves.ledger-line-thickness"),
    ("legerLineExtension", "staves.ledger-line-extension"),
    ("stemThickness", "notes.stem-thickness"),
    ("beamThickness", "beams.thickness"),
    ("beamSpacing", "beams.spacing"),
    ("slurEndpointThickness", "slurs.endpoint-thickness"),
    ("slurMidpointThickness", "slurs.midpoint-thickness"),
    ("tieEndpointThickness", "slurs.tie-endpoint-thickness"),
    ("tieMidpointThickness", "slurs.tie-midpoint-thickness"),
    ("thinBarlineThickness", "barlines.thin-thickness"),
    ("thickBarlineThickness", "barlines.thick-thickness"),
    ("barlineSeparation", "barlines.separation"),
    ("repeatBarlineDotSeparation", "barlines.repeat-dot-separation"),
    ("bracketThickness", "brackets.thickness"),
    ("hairpinThickness", "dynamics.hairpin-thickness"),
    ("tupletBracketThickness", "tuplets.bracket-thickness"),
    ("lyricLineThickness", "lyrics.extender-thickness"),
];

/// The values a font gives for them. One it leaves out stays Rastrum's.
fn recommended(v: &serde_json::Value) -> Vec<(&'static str, f64)> {
    RECOMMENDED.iter().filter_map(|(key, setting)| Some((*setting, length(&v[*key])?))).collect()
}

/// Rounded to 1/1000 staff space, as build.rs writes Bravura's table.
fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn pair(v: &serde_json::Value) -> [f64; 2] {
    [r3(v[0].as_f64().unwrap_or(0.0)), r3(v[1].as_f64().unwrap_or(0.0))]
}

/// Outlines as SVG path data in staff spaces, y down (as build.rs writes them).
struct PathOut {
    s: String,
    sp: f64,
}

impl PathOut {
    fn p(&mut self, x: f32, y: f32) {
        let x = x as f64 / self.sp;
        let y = -(y as f64) / self.sp;
        write!(self.s, "{} {} ", fmt(x), fmt(y)).unwrap();
    }
}

fn fmt(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    let s = format!("{r}");
    if s == "-0" { "0".into() } else { s }
}

impl ttf_parser::OutlineBuilder for PathOut {
    fn move_to(&mut self, x: f32, y: f32) {
        self.s.push('M');
        self.p(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.s.push('L');
        self.p(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.s.push('Q');
        self.p(x1, y1);
        self.p(x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.s.push('C');
        self.p(x1, y1);
        self.p(x2, y2);
        self.p(x, y);
    }
    fn close(&mut self) {
        self.s.push_str("Z ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notehead_metrics() {
        let g = glyph("noteheadBlack");
        assert!((g.width() - 1.18).abs() < 0.01);
        assert!(g.anchor("stemUpSE").is_some());
        assert!(!g.path.is_empty());
    }

    #[test]
    fn every_listed_glyph_is_extracted() {
        for n in GLYPH_NAMES {
            assert!(try_glyph(n).is_some(), "{n}");
        }
    }

    /// Bravura loaded at run time matches the table build.rs extracted.
    #[test]
    fn loading_bravura_matches_the_built_in_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/bravura");
        let font = std::fs::read(dir.join("Bravura.otf")).unwrap();
        let meta = std::fs::read(dir.join("bravura_metadata.json")).unwrap();
        let f = load(&font, Some(&meta)).unwrap();
        assert_eq!(f.name, "Bravura");
        assert!(f.missing.is_empty() && f.has_metadata);
        assert!(std::ptr::eq(f, load(&font, Some(&meta)).unwrap()), "loaded once");
        for (a, b) in f.glyphs.iter().zip(GLYPHS) {
            assert_eq!((a.name, a.path, a.bbox, a.advance), (b.name, b.path, b.bbox, b.advance));
            assert_eq!(a.anchors, b.anchors, "{}", a.name);
        }
        // Without metadata: boxes from the outlines, no anchors.
        let bare = load(&font, None).unwrap();
        assert!(!bare.has_metadata);
        let g = bare.glyphs.iter().find(|g| g.name == "noteheadBlack").unwrap();
        assert!((g.width() - 1.18).abs() < 0.02, "{}", g.width());
        with_font(bare, || assert!(glyph("noteheadBlack").anchor("stemUpSE").is_none()));
        assert!(glyph("noteheadBlack").anchor("stemUpSE").is_some(), "Bravura again after with_font");
        assert!(load(b"not a font", None).is_err());
        // Bravura is not variable: an axis is an error.
        let e = load_instance(&font, Some(&meta), &parse_variations(&["wght: 500".into()]).unwrap()).unwrap_err();
        assert!(e.contains("not a variable font"), "{e}");
    }

    #[test]
    fn a_fonts_own_line_weights() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/bravura");
        let font = std::fs::read(dir.join("Bravura.otf")).unwrap();
        let mut meta: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("bravura_metadata.json")).unwrap()).unwrap();
        assert!(load(&font, Some(meta.to_string().as_bytes())).unwrap().recommended.is_empty(), "Rastrum's settings are made for Bravura");
        meta["fontName"] = "Light".into();
        meta["engravingDefaults"] = serde_json::json!({ "staffLineThickness": 0.09, "stemThickness": 0.08, "hairpinThickness": -1, "octaveLineThickness": 0.07 });
        let light = load(&font, Some(meta.to_string().as_bytes())).unwrap();
        let svg = |set: &str| {
            let src = format!("#set music(font: \"Light\"{set})\n#part(violin)[ #ottava(1) c'''4 d e f |. ]");
            let opts = crate::Options { music_font: Some(light.key.into()), ..Default::default() };
            crate::engrave(&src, &opts).unwrap().systems[0].svg.clone()
        };
        let has = |svg: &str, w: &str| svg.contains(&format!("stroke-width=\"{w}\""));
        let own = svg("");
        assert!(has(&own, "0.09") && has(&own, "0.08") && has(&own, "0.07"), "{own}");
        let off = svg(", use-font-defaults: false");
        assert!(has(&off, "0.11") && has(&off, "0.12") && !has(&off, "0.09") && !has(&off, "0.07"), "{off}");
        // The score's setting wins, and what the font leaves out, or gives a
        // value that cannot be drawn, stays Rastrum's.
        let set = svg(")\n#set notes(stem-thickness: 0.2");
        assert!(has(&set, "0.09") && has(&set, "0.2") && !has(&set, "0.08"), "{set}");
        assert_eq!(light.recommended, [("staves.line-thickness", 0.09), ("notes.stem-thickness", 0.08)]);
    }

    #[test]
    fn variation_settings() {
        let v = parse_variations(&["wght: 500, opsz=20".into(), "wght: 600".into()]).unwrap();
        assert_eq!(v, vec![(*b"opsz", 20.0), (*b"wght", 600.0)]);
        assert!(parse_variations(&["weight: 5".into()]).is_err());
        assert!(parse_variations(&["wght".into()]).is_err());
        assert!(parse_variations(&["wght: heavy".into()]).is_err());
        // A variable font takes its own axes and names them when one is wrong.
        let noto = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/noto-sans/NotoSans[wdth,wght].ttf")).unwrap();
        let e = load_instance(&noto, None, &parse_variations(&["wght: 700".into()]).unwrap()).unwrap_err();
        assert!(e.contains("not a SMuFL music font"), "the axis was accepted: {e}");
        let e = load_instance(&noto, None, &parse_variations(&["opsz: 20".into()]).unwrap()).unwrap_err();
        assert!(e.contains("no `opsz` axis") && e.contains("`wght` (100 to 900, default 400)"), "{e}");
    }
}

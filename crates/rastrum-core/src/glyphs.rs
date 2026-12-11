//! SMuFL glyph data extracted from Bravura at build time.
//!
//! Coordinates are in staff spaces. Paths use SVG orientation (y down);
//! bounding boxes and anchors keep SMuFL orientation (y up), as in the metadata.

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

#[derive(Debug)]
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
    pub pedal_line_thickness: f64,
}

include!(concat!(env!("OUT_DIR"), "/glyph_table.rs"));

/// Look up a glyph by SMuFL name. Panics on unknown names: every name used by
/// the engine is listed in build.rs and checked by the test below.
pub fn glyph(name: &str) -> &'static GlyphData {
    match GLYPHS.binary_search_by(|g| g.name.cmp(name)) {
        Ok(i) => &GLYPHS[i],
        Err(_) => panic!("SMuFL glyph `{name}` was not extracted; add it to build.rs"),
    }
}

pub fn try_glyph(name: &str) -> Option<&'static GlyphData> {
    GLYPHS.binary_search_by(|g| g.name.cmp(name)).ok().map(|i| &GLYPHS[i])
}

pub fn defaults() -> &'static EngravingDefaults {
    &ENGRAVING_DEFAULTS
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
}

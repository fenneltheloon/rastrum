//! The harp signs of Carlos Salzedo's *Modern Study of the Harp* and the
//! signs for the objects a harp is played with: `c4 #salzedo(thunder)`.
//!
//! They are the SMuFL glyphs from U+E684 on. Gould (*Behind Bars*, "Harp")
//! asks for Salzedo's own signs for these techniques, each explained in words
//! at its first appearance.

/// Where a sign goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignPlace {
    /// On the side of the staff the other marks beyond it go: above, or below
    /// for the lower voice of a staff with several.
    Staff,
    Above,
    Below,
    /// Between the harp's two staves, for both hands.
    Between,
    /// On the note's stem.
    Stem,
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct HarpSign {
    pub name: &'static str,
    pub glyph: &'static str,
    pub place: SignPlace,
    /// What it asks for, in the documentation and in completion.
    pub doc: &'static str,
}

const fn s(name: &'static str, glyph: &'static str, place: SignPlace, doc: &'static str) -> HarpSign {
    HarpSign { name, glyph, place, doc }
}

use SignPlace::*;

pub static HARP_SIGNS: &[HarpSign] = &[
    s("suppleness", "harpSalzedoSlideWithSuppleness", Staff, "slide with suppleness"),
    s("oboic-flux", "harpSalzedoOboicFlux", Staff, "oboic flux"),
    s("thunder", "harpSalzedoThunderEffect", Staff, "thunder effect"),
    s("whistling", "harpSalzedoWhistlingSounds", Staff, "whistling sounds"),
    s("metallic", "harpSalzedoMetallicSounds", Staff, "metallic sounds"),
    s("metallic-one-string", "harpSalzedoMetallicSoundsOneString", Staff, "metallic sounds, one string"),
    s("tam-tam", "harpSalzedoTamTamSounds", Staff, "tam-tam sounds"),
    s("upper-end", "harpSalzedoPlayUpperEnd", Staff, "play at the upper end of the strings"),
    s("timpanic", "harpSalzedoTimpanicSounds", Staff, "timpanic sounds"),
    s("fluidic-left", "harpSalzedoFluidicSoundsLeft", Staff, "fluidic sounds, left hand"),
    s("fluidic-right", "harpSalzedoFluidicSoundsRight", Staff, "fluidic sounds, right hand"),
    s("aeolian-up", "harpSalzedoAeolianAscending", Staff, "ascending aeolian chords"),
    s("aeolian-down", "harpSalzedoAeolianDescending", Staff, "descending aeolian chords"),
    s("isolated", "harpSalzedoIsolatedSounds", Staff, "isolated sounds"),
    s("snare-drum", "harpSalzedoSnareDrum", Staff, "snare drum effect"),
    s("muffle", "harpSalzedoMuffleTotally", Between, "muffle totally"),
    s("damp-both", "harpSalzedoDampBothHands", Between, "damp with both hands"),
    s("damp-low", "harpSalzedoDampLowStrings", Staff, "damp only the low strings"),
    s("damp-below", "harpSalzedoDampBelow", Staff, "damp the strings below"),
    s("damp-above", "harpSalzedoDampAbove", Staff, "damp the strings above"),
    s("metal-rod", "harpMetalRod", Staff, "metal rod"),
    s("tuning-key", "harpTuningKey", Staff, "tuning key"),
    s("tuning-key-handle", "harpTuningKeyHandle", Staff, "handle of the tuning key"),
    s("tuning-key-shank", "harpTuningKeyShank", Staff, "shank of the tuning key"),
    s("tuning-key-gliss", "harpTuningKeyGlissando", Staff, "glissando made by retuning with the key"),
    s("string-noise", "harpStringNoiseStem", Stem, "string noise, on the stem"),
];

pub fn harp_sign(name: &str) -> Option<&'static HarpSign> {
    HARP_SIGNS.iter().find(|s| s.name == name)
}

//! How instruments sound: their General MIDI programs and MusicXML's
//! standard sound names.

use crate::instruments::Instrument;

/// What a player's instrument, or one instrument of a percussion staff,
/// sounds as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sound {
    /// MusicXML's name for the sound (`wind.flutes.flute`).
    pub id: &'static str,
    /// General MIDI program, from 1. For percussion: the drum kit.
    pub program: u8,
    /// Unpitched percussion: its General MIDI key.
    pub key: Option<u8>,
}

/// The sounds of [`crate::instruments::INSTRUMENTS`].
const SOUNDS: &[(&str, &str, u8)] = &[
    ("piccolo", "wind.flutes.flute.piccolo", 73),
    ("flute", "wind.flutes.flute", 74),
    ("alto-flute", "wind.flutes.flute.alto", 74),
    ("bass-flute", "wind.flutes.flute.bass", 74),
    ("oboe", "wind.reed.oboe", 69),
    ("oboe-d-amore", "wind.reed.oboe-damore", 69),
    ("english-horn", "wind.reed.english-horn", 70),
    ("clarinet", "wind.reed.clarinet.bflat", 72),
    ("clarinet-a", "wind.reed.clarinet.a", 72),
    ("clarinet-eb", "wind.reed.clarinet.eflat", 72),
    ("alto-clarinet", "wind.reed.clarinet.alto", 72),
    ("contra-alto-clarinet", "wind.reed.clarinet.contra-alto", 72),
    ("bass-clarinet", "wind.reed.clarinet.bass", 72),
    ("contrabass-clarinet", "wind.reed.clarinet.contrabass", 72),
    ("bassoon", "wind.reed.bassoon", 71),
    ("contrabassoon", "wind.reed.contrabassoon", 71),
    ("recorder", "wind.flutes.recorder.soprano", 75),
    ("alto-recorder", "wind.flutes.recorder.alto", 75),
    ("soprano-sax", "wind.reed.saxophone.soprano", 65),
    ("alto-sax", "wind.reed.saxophone.alto", 66),
    ("tenor-sax", "wind.reed.saxophone.tenor", 67),
    ("baritone-sax", "wind.reed.saxophone.baritone", 68),
    ("bass-sax", "wind.reed.saxophone.bass", 68),
    ("horn", "brass.french-horn", 61),
    ("tenor-horn", "brass.alto-horn", 61),
    ("trumpet", "brass.trumpet.bflat", 57),
    ("trumpet-c", "brass.trumpet.c", 57),
    ("piccolo-trumpet", "brass.trumpet.piccolo", 57),
    ("soprano-cornet", "brass.cornet.soprano", 57),
    ("cornet", "brass.cornet", 57),
    ("flugelhorn", "brass.flugelhorn", 57),
    ("trombone", "brass.trombone.tenor", 58),
    ("bass-trombone", "brass.trombone.bass", 58),
    ("contrabass-trombone", "brass.trombone.contrabass", 58),
    ("trombone-tc", "brass.trombone.tenor", 58),
    ("euphonium", "brass.euphonium", 59),
    ("euphonium-tc", "brass.euphonium", 59),
    ("baritone-tc", "brass.baritone-horn", 59),
    ("tuba", "brass.tuba", 59),
    ("tuba-eb", "brass.tuba.bass", 59),
    ("tuba-bb", "brass.tuba.subcontrabass", 59),
    ("timpani", "drum.timpani", 48),
    ("glockenspiel", "pitched-percussion.glockenspiel", 10),
    ("xylophone", "pitched-percussion.xylophone", 14),
    ("vibraphone", "pitched-percussion.vibraphone", 12),
    ("marimba", "pitched-percussion.marimba", 13),
    ("tubular-bells", "pitched-percussion.tubular-bells", 15),
    ("piano", "keyboard.piano", 1),
    ("organ", "keyboard.organ.pipe", 20),
    ("harpsichord", "keyboard.harpsichord", 7),
    ("celesta", "keyboard.celesta", 9),
    ("harp", "pluck.harp", 47),
    ("lever-harp", "pluck.celtic-harp", 47),
    ("electric-piano", "keyboard.piano.electric", 5),
    ("drawbar-organ", "keyboard.organ.drawbar", 17),
    ("keyboard", "keyboard.piano", 1),
    ("synth", "synth.tone.square", 81),
    ("accordion", "keyboard.accordion", 22),
    ("bandoneon", "keyboard.bandoneon", 24),
    ("concertina", "keyboard.concertina", 22),
    ("violin", "strings.violin", 41),
    ("viola", "strings.viola", 42),
    ("cello", "strings.cello", 43),
    ("double-bass", "strings.contrabass", 44),
    ("guitar", "pluck.guitar.nylon-string", 25),
    ("electric-guitar", "pluck.guitar.electric", 28),
    ("jazz-guitar", "pluck.guitar.electric", 27),
    ("bass-guitar", "pluck.bass.electric", 34),
    ("mandolin", "pluck.mandolin", 26),
    ("banjo", "pluck.banjo", 106),
    ("ukulele", "pluck.ukulele", 25),
    ("lute", "pluck.lute", 25),
    ("charango", "pluck.charango", 25),
    ("bouzouki", "pluck.bouzouki", 26),
    ("balalaika", "pluck.balalaika", 26),
    ("soprano", "voice.soprano", 53),
    ("mezzo-soprano", "voice.mezzo-soprano", 53),
    ("alto", "voice.alto", 53),
    ("countertenor", "voice.countertenor", 53),
    ("tenor", "voice.tenor", 53),
    ("baritone", "voice.baritone", 53),
    ("bass", "voice.bass", 53),
    ("voice", "voice.vocals", 53),
    ("sitar", "pluck.sitar", 105),
    ("sarod", "pluck.sarod", 105),
    ("bansuri", "wind.flutes.bansuri", 74),
    ("veena", "pluck.veena", 105),
    ("oud", "pluck.oud", 25),
    ("qanun", "pluck.kanun", 16),
    ("duduk", "wind.reed.duduk", 69),
    ("ney", "wind.flutes.ney", 78),
    ("santur", "pluck.santoor", 16),
    ("tar", "pluck.tar", 25),
    ("erhu", "strings.erhu", 111),
    ("pipa", "pluck.pipa", 106),
    ("guzheng", "pluck.guzheng", 108),
    ("dizi", "wind.flutes.di-zi", 74),
    ("koto", "pluck.koto", 108),
    ("shakuhachi", "wind.flutes.shakuhachi", 78),
    ("shamisen", "pluck.shamisen", 107),
    ("gayageum", "pluck.kayagum", 108),
    ("gamelan", "metal.gong", 12),
    ("kora", "pluck.kora", 47),
    ("balafon", "pitched-percussion.balafon", 13),
    ("mbira", "pitched-percussion.mbira", 109),
    ("steelpan", "metal.steel-drums", 115),
    ("quena", "wind.flutes.quena", 76),
    ("tin-whistle", "wind.flutes.whistle.tin", 79),
    ("uilleann-pipes", "wind.pipes.uilleann", 110),
    ("bagpipes", "wind.pipes.bagpipes", 110),
    ("hardanger-fiddle", "strings.fiddle.hardanger", 111),
    ("nyckelharpa", "strings.nyckelharpa", 111),
    ("harmonica", "wind.reed.harmonica", 23),
    ("didgeridoo", "brass.didgeridoo", 59),
    ("pan-flute", "wind.flutes.panpipes", 76),
];

/// Percussion instruments with a staff of their own: their keys on General
/// MIDI's percussion channel.
const PERCUSSION: &[(&str, &str, u8)] = &[
    ("snare-drum", "drum.snare-drum", 38),
    ("bass-drum", "drum.bass-drum", 35),
    ("cymbals", "metal.cymbal.crash", 49),
    ("triangle", "metal.triangle", 81),
    ("tambourine", "drum.tambourine", 54),
    ("percussion", "drum.group", 38),
    ("drums", "drum.group.set", 38),
    ("tabla", "drum.tabla", 64),
    ("djembe", "drum.djembe", 64),
    ("darbuka", "drum.darabuka", 64),
    ("riq", "drum.riq", 54),
    ("taiko", "drum.taiko", 35),
    ("congas", "drum.conga", 64),
    ("bongos", "drum.bongo", 60),
    ("timbales", "drum.timbale", 65),
    ("cajon", "drum.cajon", 36),
    ("bodhran", "drum.bodhran", 41),
];

/// The instruments of a percussion staff, by the names of
/// [`crate::instruments::DRUMS`] and [`crate::instruments::HAND_DRUMS`]:
/// what they are called, and how they sound. A stroke of a hand drum sounds
/// as the drum it is played on, so it has no sound of its own.
const DRUMS: &[(&str, &str, &str, u8)] = &[
    ("bd", "Bass Drum", "drum.bass-drum", 36),
    ("kick2", "Bass Drum 2", "drum.bass-drum", 35),
    ("sn", "Snare Drum", "drum.snare-drum", 38),
    ("ss", "Side Stick", "drum.snare-drum", 37),
    ("hh", "Hi-Hat", "metal.hi-hat", 42),
    ("hho", "Open Hi-Hat", "metal.hi-hat", 46),
    ("hhp", "Pedal Hi-Hat", "metal.hi-hat", 44),
    ("ride", "Ride Cymbal", "metal.cymbal.ride", 51),
    ("rb", "Ride Bell", "metal.cymbal.ride", 53),
    ("cr", "Crash Cymbal", "metal.cymbal.crash", 49),
    ("spl", "Splash Cymbal", "metal.cymbal.splash", 55),
    ("ch", "China Cymbal", "metal.cymbal.chinese", 52),
    ("tomh", "High Tom", "drum.tom-tom", 50),
    ("tomm", "Middle Tom", "drum.tom-tom", 47),
    ("ft", "Floor Tom", "drum.tom-tom", 43),
    ("ftl", "Low Floor Tom", "drum.tom-tom", 41),
    ("cb", "Cowbell", "metal.bells.cowbell", 56),
    ("tamb", "Tambourine", "drum.tambourine", 54),
    ("cl", "Hand Clap", "effect.hand-clap", 39),
    ("ws", "Wood Block", "wood.wood-block", 76),
];

/// The strokes of a hand drum.
const STROKES: &[(&str, &str)] = &[("x", "Open"), ("hi", "High"), ("lo", "Low"), ("mute", "Muted"), ("rim", "Rim")];

/// The sound of an instrument.
pub(crate) fn of(inst: &Instrument) -> Option<Sound> {
    let pitched = SOUNDS.iter().chain(PERCUSSION).find(|s| s.0 == inst.id)?;
    let unpitched = inst.percussion && PERCUSSION.iter().any(|s| s.0 == inst.id);
    Some(Sound { id: pitched.1, program: if unpitched { 1 } else { pitched.2 }, key: unpitched.then_some(pitched.2) })
}

/// The instrument that has this MusicXML sound.
pub(super) fn instrument(id: &str) -> Option<&'static Instrument> {
    let id = SOUNDS.iter().chain(PERCUSSION).find(|s| s.1 == id)?.0;
    crate::instruments::lookup(id)
}

/// The first instrument with this General MIDI program, from 1.
pub(super) fn instrument_of_program(program: u8) -> Option<&'static Instrument> {
    // The programs that have no instrument of their own: other pianos and
    // organs, basses, string sections and choirs.
    let id = match program {
        2..=4 => "piano",
        6 => "electric-piano",
        18 | 19 => "drawbar-organ",
        21 => "organ",
        29..=32 => "electric-guitar",
        33 | 35..=40 => "bass-guitar",
        45 | 46 | 49..=52 => "violin",
        54 | 55 => "voice",
        62..=64 => "trumpet",
        _ => SOUNDS.iter().find(|s| s.2 == program)?.0,
    };
    crate::instruments::lookup(id)
}

/// The instrument of a drum set with this key on General MIDI's percussion
/// channel.
pub(super) fn drum_of_key(key: u8) -> Option<&'static str> {
    let key = match key {
        40 => 38,
        45 | 48 => 47,
        57 => 49,
        59 => 51,
        77 => 76,
        k => k,
    };
    DRUMS.iter().find(|d| d.3 == key).map(|d| d.0)
}

/// The first instrument of a drum set with this MusicXML sound.
pub(super) fn drum_of_sound(id: &str) -> Option<&'static str> {
    DRUMS.iter().find(|d| d.2 == id).map(|d| d.0)
}

/// The stroke that [`drum`] names a player's instrument by: `Tabla (High)`.
pub(super) fn stroke(name: &str) -> Option<&'static str> {
    let name = name.strip_suffix(')')?.rsplit_once('(')?.1;
    STROKES.iter().find(|s| s.1 == name).map(|s| s.0)
}

/// The name and sound of an instrument of a percussion staff, written as
/// `drum` in music for `inst`.
pub(crate) fn drum(inst: &Instrument, drum: &str) -> Option<(String, Sound)> {
    if let Some(d) = DRUMS.iter().find(|d| d.0 == drum).filter(|_| inst.staff_lines >= 5) {
        return Some((d.1.to_string(), Sound { id: d.2, program: 1, key: Some(d.3) }));
    }
    let stroke = STROKES.iter().find(|s| s.0 == drum)?;
    let own = of(inst)?;
    // General MIDI's pairs: the high and low bongo, conga, timbale and wood
    // block, and the muted conga, stand next to each other.
    let key = own.key.map(|k| match (inst.id, stroke.0) {
        ("congas" | "tabla" | "djembe" | "darbuka", "hi") => 63,
        ("congas" | "tabla" | "djembe" | "darbuka", "mute" | "rim") => 62,
        ("bongos" | "timbales", "lo") => k + 1,
        _ => k,
    });
    Some((format!("{} ({})", inst.name, stroke.1), Sound { key, ..own }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{Family, DRUMS as KIT, HAND_DRUMS, INSTRUMENTS};

    #[test]
    fn every_instrument_has_a_sound() {
        for i in INSTRUMENTS.iter().filter(|i| i.family != Family::Sketch) {
            let s = of(i).unwrap_or_else(|| panic!("{} has no sound", i.id));
            assert!((1..=128).contains(&s.program), "{}", i.id);
            assert_eq!(s.key.is_some(), i.percussion, "{}", i.id);
        }
        for (id, ..) in SOUNDS.iter().chain(PERCUSSION) {
            assert!(INSTRUMENTS.iter().any(|i| i.id == *id), "{id} is not an instrument");
        }
    }

    #[test]
    fn every_drum_has_a_sound() {
        let kit = INSTRUMENTS.iter().find(|i| i.id == "drums").unwrap();
        for d in KIT {
            assert!(drum(kit, d.names[0]).is_some(), "{}", d.names[0]);
        }
        let congas = INSTRUMENTS.iter().find(|i| i.id == "congas").unwrap();
        for d in HAND_DRUMS {
            assert!(drum(congas, d.names[0]).is_some(), "{}", d.names[0]);
        }
    }
}

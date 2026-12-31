//! Which of Rastrum's instruments a part of a file is for.

use super::read::{Player, RawPart};
use crate::instruments::{lookup, Family, Instrument, DRUMS, INSTRUMENTS};
use crate::musicxml::sounds;
use crate::pitch::Interval;

/// Names of instruments in the languages of scores, and the ways they are
/// shortened, where Rastrum's own names and aliases do not have them.
/// Compared without case, dots, numbers and accents.
const NAMES: &[(&str, &[&str])] = &[
    ("piccolo", &["ottavino", "flauto piccolo", "kleine flote", "petite flute", "piccolo flute"]),
    ("flute", &["flauto", "flauti", "flauto traverso", "flote", "floten", "flutes", "grande flute", "traverso"]),
    ("oboe", &["oboi", "oboes", "hautbois", "hoboe", "hoboen", "hob"]),
    ("english-horn", &["cor anglais", "corno inglese", "englisch horn", "englischhorn", "eng hn", "oboe da caccia"]),
    ("clarinet", &["clarinetto", "clarinetti", "clarinets", "klarinette", "klarinetten", "clarinette", "klar", "clar"]),
    ("bass-clarinet", &["clarinetto basso", "bassklarinette", "clarinette basse", "bs cl"]),
    ("bassoon", &["fagotto", "fagotti", "fagotte", "basson", "bassoons", "fag", "bn"]),
    ("contrabassoon", &["contrafagotto", "kontrafagott", "contrebasson", "double bassoon", "c bn", "cbn"]),
    ("recorder", &["blockflote", "flauto dolce", "flute a bec", "recorders"]),
    ("soprano-sax", &["soprano sax", "sop sax"]),
    ("alto-sax", &["alto sax", "altsaxophon", "saxophone", "sax"]),
    ("tenor-sax", &["tenor sax", "tenorsaxophon", "ten sax"]),
    ("baritone-sax", &["baritone sax", "bari sax", "baritonsaxophon"]),
    ("horn", &["corno", "corni", "horner", "horns", "cor", "cors", "waldhorn", "french horn", "f horn"]),
    ("trumpet", &["tromba", "trombe", "trompete", "trompeten", "trompette", "trompettes", "trumpets", "clarino", "trp", "tr", "trpt"]),
    ("trombone", &["tromboni", "posaune", "posaunen", "trombones", "tenor trombone", "trb", "pos"]),
    ("bass-trombone", &["trombone basso", "bassposaune"]),
    ("cornet", &["cornetto", "kornett", "cornets"]),
    ("tuba", &["bass tuba", "basstuba"]),
    ("timpani", &["pauken", "timbales orchestral", "kettledrums", "pk"]),
    ("snare-drum", &["kleine trommel", "caisse claire", "tamburo", "side drum"]),
    ("bass-drum", &["grosse trommel", "grosse caisse", "gran cassa"]),
    ("cymbals", &["cymbal", "becken", "piatti", "cymbales"]),
    ("glockenspiel", &["campanelli", "glsp"]),
    ("tubular-bells", &["chimes", "campane", "glocken"]),
    ("piano", &["pianoforte", "klavier", "pianof", "pfte", "pf", "fortepiano", "clavier", "grand piano", "acoustic grand piano", "pno"]),
    ("organ", &["orgel", "organo", "orgue", "pipe organ", "church organ"]),
    ("harpsichord", &["cembalo", "clavecin", "clavicembalo", "continuo", "basso continuo", "bass continuo"]),
    ("celesta", &["celeste"]),
    ("harp", &["arpa", "harfe", "harpe", "hp"]),
    ("violin", &["violino", "violini", "violine", "violinen", "violon", "violons", "violins", "vl", "vln", "vlns", "geige", "fiddle", "v"]),
    ("viola", &["viole", "violas", "bratsche", "bratschen", "alto viola", "altos", "va", "vla", "br"]),
    ("cello", &["violoncello", "violoncelli", "violoncelle", "violoncelles", "cellos", "celli", "vc", "vcl", "vcllo", "violoncell"]),
    ("double-bass", &["contrabasso", "contrabassi", "contrabass", "kontrabass", "kontrabasse", "contrebasse", "contrebasses", "double basses", "basses", "violone", "string bass", "kb", "cb"]),
    ("guitar", &["gitarre", "guitare", "chitarra", "acoustic guitar", "classical guitar", "nylon guitar", "steel guitar"]),
    ("electric-guitar", &["electric guitar", "e guitar", "egitarre", "distortion guitar", "overdriven guitar", "lead guitar", "rhythm guitar"]),
    ("bass-guitar", &["bass guitar", "electric bass", "e bass", "fretless bass", "ebass"]),
    ("drums", &["drum set", "drum kit", "drumset", "drumkit", "schlagzeug", "batterie", "kit"]),
    ("percussion", &["schlagwerk", "percussioni", "batteria"]),
    ("soprano", &["sopran", "sopranos", "soprani", "canto", "cantus", "superius", "discantus", "sop", "treble voice"]),
    ("alto", &["alt", "altus", "contralto", "altos voice", "contratenor altus"]),
    ("countertenor", &["counter tenor", "contratenor"]),
    ("tenor", &["tenore", "tenori", "tenors", "ten", "quinto", "quintus", "solus tenor"]),
    ("baritone", &["bariton", "baritono", "barytone"]),
    ("bass", &["basso", "bassus", "basse", "bassi", "contratenor bassus"]),
    ("voice", &["singstimme", "gesang", "chant", "vocal", "lead", "melody"]),
];

/// A name to compare: lower case, without accents, dots, numbers (`2`, `II.`,
/// `1st`) and the key of the instrument (`in B♭`).
fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            '♭' => out.push('b'),
            '♯' => out.push('#'),
            c if c.is_alphanumeric() || c == '#' => out.push(c),
            _ => out.push(' '),
        }
    }
    let mut words: Vec<&str> = out.split_whitespace().collect();
    if let Some(i) = words.iter().position(|w| *w == "in").filter(|i| *i > 0) {
        words.truncate(i);
    }
    let number = |w: &str| {
        let digits = w.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        matches!(w, "i" | "ii" | "iii" | "iv" | "v" | "vi" | "and" | "u" | "solo" | "soli" | "div") || !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
    };
    let kept: Vec<&str> = words.iter().copied().filter(|w| !number(w)).collect();
    let kept = if kept.is_empty() { words } else { kept };
    kept.iter().map(|w| w.trim_end_matches(|c: char| c.is_ascii_digit())).collect::<Vec<_>>().join(" ")
}

fn by_name(name: &str) -> Option<&'static Instrument> {
    let name = plain(name);
    let find = |name: &str| {
        if name.is_empty() {
            return None;
        }
        // The voice before the guitar that is also called `Bass`.
        let voice = INSTRUMENTS.iter().find(|i| i.family == Family::Voice && i.id == name);
        // Ids and aliases of one or two letters stand for too many things.
        let own = INSTRUMENTS.iter().filter(|i| !i.is_sketch()).find(|i| {
            [i.name, i.short].iter().any(|n| plain(n) == name) || std::iter::once(&i.id).chain(i.aliases).any(|n| n.len() > 2 && n.replace('-', " ") == name)
        });
        NAMES.iter().find(|n| n.1.contains(&name)).and_then(|n| lookup(n.0)).or(voice).or(own)
    };
    // The whole name, then its last and first words: `Bb Clarinet`,
    // `Soprano Oboe`.
    find(&name).or_else(|| {
        let words: Vec<&str> = name.split(' ').filter(|w| w.len() > 2).collect();
        name.contains(' ').then(|| (0..words.len()).find_map(|i| find(&words[i..].join(" "))).or_else(|| (1..words.len()).rev().find_map(|i| find(&words[..i].join(" "))))).flatten()
    })
}

fn by_sound(sound: &str) -> Option<&'static Instrument> {
    let mut sound = sound;
    loop {
        if let Some(i) = sounds::instrument(sound) {
            return Some(i);
        }
        // A kind of an instrument is that instrument: `strings.violin.baroque`.
        sound = &sound[..sound.rfind('.')?];
    }
}

/// What a part is known by when its instruments are looked for.
pub(super) struct Clues<'a> {
    pub percussion: bool,
    pub lines: u8,
    pub staves: usize,
    pub sung: bool,
    pub fretted: bool,
    /// From written to sounding pitch, if the file says.
    pub transposition: Option<Interval>,
    pub part: &'a RawPart<'a>,
}

/// The instrument of a part, or of one of its players. `None`: nothing tells.
pub(super) fn choose(player: Option<&Player>, clues: &Clues) -> Option<&'static Instrument> {
    let part = clues.part;
    let first = part.players.first().map(|p| p.id.as_str());
    // The names of the part are those of its first instrument.
    let own = player.is_none_or(|p| Some(p.id.as_str()) == first);
    let mut names: Vec<&str> = vec![];
    if own {
        names.push(&part.name);
    }
    names.extend(player.map(|p| p.name.as_str()));
    if own {
        names.extend(part.short.as_deref());
    }
    let named = names.iter().find_map(|n| by_name(n));
    if clues.percussion {
        let kit = part.players.len() > 1 || clues.lines >= 5;
        let sound = player.filter(|_| part.players.len() < 2).and_then(|p| p.sound.as_deref()).and_then(by_sound);
        let fits = |i: &&Instrument| i.percussion && (i.staff_lines >= 5) == (clues.lines >= 5);
        return named.filter(fits).or(sound.filter(fits)).or_else(|| lookup(if kit { "drums" } else { "percussion" }));
    }
    let pitched = |i: &&Instrument| !i.percussion;
    let sound = player.and_then(|p| p.sound.as_deref()).and_then(by_sound).filter(pitched);
    // The name knows a clarinet in A; the sound a synthesizer called "Lead".
    let program = || player.and_then(|p| p.program).filter(|p| *p > 1).and_then(sounds::instrument_of_program);
    let mut found = sound.filter(|s| named.is_none_or(|n| n.family != s.family)).or(named.filter(pitched)).or_else(program);
    // `Alto` and `Bass` are instruments too, and `Tenor` may be a saxophone.
    if found.is_some_and(|i| i.family == Family::Voice) && !clues.sung {
        found = program().filter(|i| !matches!(i.family, Family::Keyboard | Family::Voice)).or(found);
    }
    if clues.staves > 1 && found.is_none_or(|i| i.clefs.len() < 2) && found.is_none_or(|i| i.family == Family::Voice) {
        found = lookup("piano");
    }
    let found = found.or_else(|| {
        lookup(match () {
            _ if clues.sung => "voice",
            _ if clues.fretted => "guitar",
            _ => return None,
        })
    })?;
    Some(clues.transposition.map_or(found, |t| transposed(found, t)))
}

/// The instrument of the same kind that transposes as the file does: the
/// clarinet in A for one that sounds a third lower.
fn transposed(found: &'static Instrument, t: Interval) -> &'static Instrument {
    if found.transposition == t {
        return found;
    }
    let kind = |i: &Instrument| i.id.split('-').next_back().unwrap_or("").to_string();
    let root = |id: &str| ["clarinet", "sax", "trumpet", "flute", "recorder", "horn"].into_iter().find(|r| id.contains(r)).map(str::to_string);
    let own = root(found.id).unwrap_or_else(|| kind(found));
    let same = |i: &&Instrument| i.family == found.family && root(i.id).unwrap_or_else(|| kind(i)) == own;
    // A natural horn in E♭ is no tenor horn.
    let band = |i: &&Instrument| (i.tradition == "brass band") == (found.tradition == "brass band");
    INSTRUMENTS.iter().filter(same).filter(band).find(|i| i.transposition == t).unwrap_or(found)
}

/// The name of an instrument of a percussion staff: by its key on General
/// MIDI's percussion channel, or where its notes stand.
pub(super) fn drum(inst: &Instrument, player: Option<&Player>, pos: i32, head: Option<&str>) -> String {
    if inst.staff_lines < 5 {
        if let Some(s) = player.and_then(|p| sounds::stroke(&p.name)) {
            return s.into();
        }
        return match (head, pos) {
            (Some("x"), _) => "mute",
            (Some("circle-x"), _) => "rim",
            (_, 1..) => "hi",
            (_, 0) => "x",
            (_, _) => "lo",
        }
        .into();
    }
    let known = player.and_then(|p| p.key).and_then(sounds::drum_of_key).or_else(|| player.and_then(|p| p.sound.as_deref()).and_then(sounds::drum_of_sound));
    if let Some(d) = known {
        return d.into();
    }
    use crate::instruments::Notehead::*;
    let shape = match head {
        Some("x") => X,
        Some("circle-x") => CircleX,
        Some("diamond") => Diamond,
        Some("triangle") => Triangle,
        _ => Normal,
    };
    // The one with this head, then the one that stands nearest.
    let near = |d: &&crate::instruments::DrumNote| (d.head != shape, (d.pos - pos).abs());
    DRUMS.iter().min_by_key(near).map_or("sn", |d| d.names[0]).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> &'static str {
        by_name(name).map_or("", |i| i.id)
    }

    #[test]
    fn names_of_instruments() {
        for (name, id) in [
            ("Violin I", "violin"), ("Violino II.", "violin"), ("1st Violin", "violin"), ("Vl. 2", "violin"), ("Violoncello.", "cello"), ("Bb Clarinet", "clarinet"), ("Clarinet in A", "clarinet"),
            ("Flöte 1", "flute"), ("Horn 2 in F", "horn"), ("Trumpet 1,2", "trumpet"), ("Oboe d'amore", "oboe-d-amore"), ("Kontrabaß", "double-bass"), ("Bass Clarinet in Bb", "bass-clarinet"),
            ("Bass", "bass"), ("Tenor", "tenor"), ("Contratenor", "countertenor"), ("Cantus II", "soprano"), ("Electric Piano", "electric-piano"), ("Drumset", "drums"), ("MusicXML Part", ""), ("", ""),
            ("English Horn", "english-horn"), ("Alto Sax", "alto-sax"), ("Soprano Oboe 1 Violin1", "violin"),
        ] {
            assert_eq!(named(name), id, "{name}");
        }
    }

    #[test]
    fn every_name_is_of_an_instrument() {
        for (id, names) in NAMES {
            assert!(lookup(id).is_some(), "{id}");
            for n in *names {
                assert_eq!(plain(n), *n, "{n} is not in its plain form");
            }
        }
    }

    #[test]
    fn transpositions_choose_among_a_kind() {
        let i = |id| lookup(id).unwrap();
        assert_eq!(transposed(i("clarinet"), Interval::new(-2, -3)).id, "clarinet-a");
        assert_eq!(transposed(i("trumpet"), Interval::UNISON).id, "trumpet-c");
        assert_eq!(transposed(i("violin"), Interval::new(-1, -2)).id, "violin");
        assert_eq!(transposed(i("horn"), Interval::new(-5, -9)).id, "horn");
    }
}

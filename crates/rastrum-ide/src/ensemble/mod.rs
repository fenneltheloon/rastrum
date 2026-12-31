//! Ensembles: who plays in a score. The new score wizard of the desktop
//! editor builds one by hand; [`read`] builds one from the shorthand that
//! publishers and orchestras use, `2.2.2.2 - 4.2.3.1 - timp - strings`, and
//! [`write()`] writes one in it.
//!
//! No standard fixes the shorthand. What is read here is the common ground of
//! the forms described in Wikipedia's "Shorthand for orchestra
//! instrumentation" (Boosey & Hawkes, Chester Novello, Daniels), and the
//! customs of bands, choirs, big bands and pit orchestras. What is written
//! follows Gould, *Behind Bars* (p. 503): `(III = piccolo)` says which player
//! doubles.

mod names;
mod read;
mod write;

use rastrum_core::instruments::{lookup, Family, Instrument};

pub use read::{read, Reading, Trouble};
pub use write::write;

/// One player, or one section that reads one part, such as the violas.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// The instrument they start on: an id of the instrument table.
    pub instrument: &'static str,
    /// The other instruments they play.
    pub doubles: Vec<&'static str>,
    /// A soloist, who stands apart from the players of the same instrument.
    pub solo: bool,
    /// Which choir a singer is in, from 1, if there are several; else 0.
    pub choir: u8,
    /// How many play a string section's part, if it was said.
    pub count: Option<u16>,
    /// A name of their own: `Reed 1`.
    pub name: Option<String>,
}

impl Player {
    pub fn new(instrument: &'static str) -> Player {
        Player { instrument, doubles: vec![], solo: false, choir: 0, count: None, name: None }
    }

    pub fn instrument(&self) -> &'static Instrument {
        lookup(self.instrument).expect("players hold instruments of the table")
    }

    /// Whether two players are numbered together: Flute 1, Flute 2.
    fn alike(&self, other: &Player) -> bool {
        self.name.is_none() && other.name.is_none() && (self.instrument, self.solo, self.choir) == (other.instrument, other.solo, other.choir)
    }
}

/// What a player is called in the score.
#[derive(Clone, Debug, PartialEq)]
pub struct Names {
    /// The part's label: `flute2`.
    pub label: String,
    /// `Flute 2`.
    pub name: String,
    /// `Fl. 2`.
    pub short: String,
}

/// The kinds of ensemble that differ in the order of their staves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Orchestra,
    /// About six players or fewer, or up to eight winds.
    Small,
    Band,
    BrassBand,
    /// Big bands, combos and rock bands.
    Rhythm,
}

fn kind(players: &[Player]) -> Kind {
    let has = |ids: &[&str]| players.iter().any(|p| ids.contains(&p.instrument));
    let family = |f: Family| players.iter().any(|p| p.instrument().family == f);
    let winds = players.iter().all(|p| matches!(p.instrument().family, Family::Woodwind) || p.instrument == "horn");
    if has(&["tenor-horn", "soprano-cornet"]) {
        Kind::BrassBand
    } else if family(Family::Rhythm) && !has(&["violin", "viola", "cello", "timpani"]) {
        Kind::Rhythm
    } else if players.len() <= if winds { 8 } else { 6 } {
        Kind::Small
    } else if has(&["violin", "viola", "cello"]) || !family(Family::Saxophone) {
        Kind::Orchestra
    } else {
        Kind::Band
    }
}

/// Woodwinds and brass from the top of the score down. Instruments that are
/// not here come after those of their family that are.
const ORDER: &[&str] = &[
    "piccolo", "flute", "alto-flute", "bass-flute", "recorder", "alto-recorder", "oboe", "oboe-d-amore", "english-horn", "clarinet-eb", "clarinet", "clarinet-a",
    "alto-clarinet", "bass-clarinet", "contra-alto-clarinet", "contrabass-clarinet", "bassoon", "contrabassoon", "soprano-sax", "alto-sax", "tenor-sax", "baritone-sax",
    "bass-sax", "horn", "soprano-cornet", "cornet", "piccolo-trumpet", "trumpet", "trumpet-c", "flugelhorn", "tenor-horn", "baritone-tc", "trombone-tc", "trombone",
    "bass-trombone", "contrabass-trombone", "euphonium-tc", "euphonium", "tuba-eb", "tuba-bb", "tuba", "timpani", "glockenspiel", "xylophone", "vibraphone", "marimba",
    "tubular-bells", "percussion", "snare-drum", "bass-drum", "cymbals", "triangle", "tambourine", "drums", "guitar", "jazz-guitar", "electric-guitar", "mandolin", "banjo", "ukulele", "lute", "harp", "lever-harp",
    "celesta", "piano", "harpsichord", "electric-piano", "drawbar-organ", "keyboard", "synth", "accordion", "bandoneon", "organ", "voice", "soprano", "mezzo-soprano", "alto", "countertenor",
    "tenor", "baritone", "bass", "violin", "viola", "cello", "double-bass", "bass-guitar",
];

/// Where a player stands in the score: Gould, *Behind Bars*, pp. 511–515 for
/// orchestras and small ensembles, pp. 541 and 547 for wind and brass bands.
fn place(p: &Player, kind: Kind, players: usize, keyboard: bool) -> (u8, u8, usize) {
    use Family::*;
    let i = p.instrument();
    let within = ORDER.iter().position(|o| *o == p.instrument).unwrap_or(ORDER.len());
    let small = kind == Kind::Small;
    let group = match i.family {
        // Alone with a keyboard the voice is right above it, but on top of a
        // trio, and on top where there is no keyboard.
        Voice if small => if keyboard && players > 3 { 80 } else { 0 },
        // Above the strings of an orchestra, a solo singer over the choir.
        Voice => match (kind, p.solo) {
            (Kind::Orchestra, true) => 60,
            (Kind::Orchestra, false) => 61,
            (_, solo) => 1 - solo as u8,
        },
        _ if p.solo => if kind == Kind::Orchestra { 62 } else { 0 },
        // In a wind quintet or octet the horns are above the bassoons.
        Woodwind if small && p.instrument.contains("bassoon") => 13,
        Woodwind | Sketch => 10,
        Saxophone => 14,
        Brass if small && i.id == "horn" && players > 2 => 12,
        Brass if small => 15,
        // A reed player's or a horn's place in a big band is below the trumpets.
        Brass if kind == Kind::Rhythm && i.id == "horn" => 21,
        Brass if kind == Kind::Rhythm => if within <= order("flugelhorn") { 20 } else { 22 },
        Brass => 20,
        Percussion if kind == Kind::Rhythm => 44,
        Percussion if matches!(kind, Kind::Band | Kind::BrassBand) => if i.id == "timpani" { 70 } else { 71 },
        Percussion => if i.id == "timpani" { 30 } else { 31 },
        // The drums of a band are at its foot.
        Rhythm if i.id == "drums" => if kind == Kind::Orchestra { 32 } else { 72 },
        Rhythm if i.id == "bass-guitar" => if kind == Kind::Orchestra { 46 } else { 69 },
        // A keyboard player reads from the score of a small ensemble.
        Keyboard if small => 90,
        PluckedStrings | Rhythm => 40,
        Keyboard => 45,
        World => 47,
        // Below the brass of a wind band; with the rhythm section of a combo.
        Strings if i.id == "double-bass" && kind == Kind::Rhythm => 68,
        Strings if i.id == "double-bass" && matches!(kind, Kind::Band | Kind::BrassBand) => 25,
        Strings => 65,
    };
    // Brass by pitch, the horn below the trumpets, in a brass quintet.
    let group = if small && group == 12 && players <= 6 && p.instrument == "horn" && kind == Kind::Small { 12 } else { group };
    (group, p.choir, within)
}

fn order(id: &str) -> usize {
    ORDER.iter().position(|o| *o == id).unwrap_or(ORDER.len())
}

/// The place of each player of `players`.
fn places(players: &[Player]) -> Vec<(u8, u8, usize)> {
    let k = kind(players);
    let keyboard = players.iter().any(|p| p.instrument().family == Family::Keyboard);
    // With trumpets, the horn of a small ensemble is between them and the
    // trombones; with woodwinds alone, between the clarinets and the bassoons.
    let trumpets = players.iter().any(|p| p.instrument().family == Family::Brass && order(p.instrument) < order("tenor-horn") && p.instrument != "horn");
    players
        .iter()
        .map(|p| {
            let mut at = place(p, k, players.len(), keyboard);
            if k == Kind::Small && trumpets && p.instrument().family == Family::Brass {
                at.0 = if p.instrument == "horn" { 16 } else if at.2 <= order("flugelhorn") { 15 } else { 17 };
            }
            at
        })
        .collect()
}

/// Put the players in score order. Those of one instrument keep theirs.
pub fn sort(players: &mut Vec<Player>) {
    let at = places(players);
    let mut both: Vec<_> = at.into_iter().zip(std::mem::take(players)).collect();
    both.sort_by_key(|b| b.0);
    players.extend(both.into_iter().map(|b| b.1));
}

/// Add a player where they belong in the score, and say where that is. The
/// others keep their order, which may have been changed by hand.
pub fn add(players: &mut Vec<Player>, player: Player) -> usize {
    players.push(player);
    let at = places(players);
    let last = players.len() - 1;
    let to = at[..last].iter().rposition(|p| *p <= at[last]).map_or(0, |i| i + 1);
    let player = players.pop().expect("just pushed");
    players.insert(to, player);
    to
}

/// The labels and names of the players, numbered where several play the same
/// instrument.
pub fn names(players: &[Player]) -> Vec<Names> {
    let mut out: Vec<Names> = vec![];
    for (n, p) in players.iter().enumerate() {
        let i = p.instrument();
        let total = players.iter().filter(|o| p.alike(o)).count();
        let number = players[..n].iter().filter(|o| p.alike(o)).count() + 1;
        let (mut label, mut name, mut short) = (i.id.to_string(), i.name.to_string(), i.short.to_string());
        if let Some(own) = &p.name {
            label = slug(own);
            short = abbreviate(own);
            name = own.clone();
        } else {
            if p.solo {
                (label, name, short) = (format!("solo-{label}"), format!("Solo {name}"), format!("Solo {short}"));
            }
            if p.choir > 0 {
                (label, name, short) = (format!("choir{}-{label}", p.choir), format!("Choir {} {name}", p.choir), format!("{} {short}", p.choir));
            }
            if total > 1 {
                // Violins are counted in Roman numerals by custom.
                let count = if i.id == "violin" { rastrum_core::work::roman(number) } else { number.to_string() };
                (label, name, short) = (format!("{label}{number}"), format!("{name} {count}"), format!("{short} {count}"));
            }
        }
        // Two players may have been given one name.
        let free = |l: &str| !out.iter().any(|o| o.label == l);
        if !free(&label) {
            label = (2..).map(|k| format!("{label}-{k}")).find(|l| free(l)).expect("a free label");
        }
        out.push(Names { label, name, short });
    }
    out
}

/// `Reed 1` → `Rd. 1`; other names are short enough or cut.
fn abbreviate(name: &str) -> String {
    let words: Vec<String> = name
        .split_whitespace()
        .map(|w| match w {
            "Reed" => "Rd.".into(),
            "Woodwind" => "Ww.".into(),
            "Keyboard" => "Kbd.".into(),
            "Percussion" => "Perc.".into(),
            w if w.chars().count() > 5 => format!("{}.", w.chars().take(4).collect::<String>()),
            w => w.to_string(),
        })
        .collect();
    words.join(" ")
}

/// A label or a file name from a title: `Allegro con brio` →
/// `allegro-con-brio`.
pub fn slug(title: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        // The letters of the Latin alphabet without their accents.
        let c = match c {
            'à'..='å' | 'À'..='Å' => 'a',
            'è'..='ë' | 'È'..='Ë' => 'e',
            'ì'..='ï' | 'Ì'..='Ï' => 'i',
            'ò'..='ö' | 'Ò'..='Ö' | 'ø' | 'Ø' => 'o',
            'ù'..='ü' | 'Ù'..='Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if matches!(c, '\'' | '’') {
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) { format!("m-{s}").trim_end_matches('-').into() } else { s }
}

/// An ensemble to start from.
pub struct Preset {
    pub group: &'static str,
    pub title: &'static str,
    /// The players, in the shorthand.
    pub shorthand: &'static str,
}

const fn preset(group: &'static str, title: &'static str, shorthand: &'static str) -> Preset {
    Preset { group, title, shorthand }
}

pub const PRESETS: &[Preset] = &[
    preset("Orchestra", "Classical orchestra", "2.2.2.2 - 2.2.0.0 - timp - strings"),
    preset("Orchestra", "Symphony orchestra", "3(III=picc).3(III=corA).3(III=bcl).3(III=cbn) - 4.3.3.1 - timp.perc(3) - hp - strings"),
    preset("Orchestra", "Chamber orchestra", "1.1.1.1 - 1.1.1.0 - timp.perc - strings"),
    preset("Orchestra", "String orchestra", "strings"),
    preset("Band", "Concert band", "picc.2fl.2ob.Ebcl.3cl.bcl.2bn - 2asax.tsax.barsax - 4hn.3tpt.2tbn.btbn.euph.tba - timp.perc(3)"),
    preset("Band", "Brass band", "sop cornet.4cnt.flg.3 tenor horn.2bari tc.2tbn tc.btbn.euph tc.Eb bass.Bb bass - timp.perc(2)"),
    preset("Band", "Big band", "5.4.4.4"),
    preset("Band", "Jazz combo", "tpt.tsax.pf.bass.drums"),
    preset("Band", "Rock band", "voice.2gtr.kbd.bass.drums"),
    preset("Band", "Pit orchestra", "Reed 1 (fl, picc, cl, asax).Reed 2 (ob, corA, cl, tsax).Reed 3 (cl, bcl, bn, barsax) - 2tpt.tbn - perc.drums - gtr.2kbd - vn.vc.db"),
    preset("Choir", "Mixed choir (SATB)", "SATB"),
    preset("Choir", "Mixed choir and piano", "SATB.pf"),
    preset("Choir", "Treble choir (SSA)", "SSA"),
    preset("Choir", "Low choir (TTBB)", "TTBB"),
    preset("Choir", "Double choir", "SATB.SATB"),
    preset("Chamber music", "Piano", "pf"),
    preset("Chamber music", "Voice and piano", "voice.pf"),
    preset("Chamber music", "Violin and piano", "vn.pf"),
    preset("Chamber music", "String quartet", "2vn.va.vc"),
    preset("Chamber music", "Piano trio", "vn.vc.pf"),
    preset("Chamber music", "Piano quintet", "2vn.va.vc.pf"),
    preset("Chamber music", "Wind quintet", "fl.ob.cl.hn.bn"),
    preset("Chamber music", "Brass quintet", "2tpt.hn.tbn.tba"),
    preset("Chamber music", "Saxophone quartet", "ssax.asax.tsax.barsax"),
    preset("Chamber music", "Pierrot ensemble", "fl(picc).cl(bcl).vn(va).vc.pf"),
];

#[cfg(test)]
mod tests;

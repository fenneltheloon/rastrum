//! New scores and projects: the files the new score wizard of the desktop
//! editor and `rastrum new` write.

use rastrum_core::instruments::{Family, Instrument};

use crate::ensemble::{names, slug, write, Names, Player};

/// How a new score is divided into files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Files {
    /// Everything in one file.
    One,
    /// A project folder with one file for each player, and with movements for
    /// each player and movement.
    Players,
    /// A project folder with one file for each movement.
    Movements,
}

/// What the parts have in them at first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Music {
    /// This many bars of rest.
    Rests(u32),
    /// Two bars of notes, to see that it works.
    Notes,
}

/// The paper of the parts and of a score that fits on it. A larger score gets
/// twice its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    /// As large as the music.
    Auto,
    A4,
    Letter,
}

/// A score to be made.
#[derive(Clone, Debug)]
pub struct Setup {
    pub title: String,
    pub composer: String,
    pub players: Vec<Player>,
    /// What `#key` takes: `C`, `bf`, `d dorian`. Empty for none.
    pub key: String,
    /// What `#meter` takes: `4/4`.
    pub time: String,
    /// The length of an upbeat, `4` or `8.`, or empty.
    pub upbeat: String,
    /// `Andante`, or empty.
    pub tempo: String,
    pub music: Music,
    /// The titles of the movements, if there are several.
    pub movements: Vec<String>,
    pub files: Files,
    pub paper: Paper,
    /// Players of one instrument share staves in the full score.
    pub condensed: bool,
    /// The full score at sounding pitch.
    pub concert: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            title: String::new(),
            composer: String::new(),
            players: vec![],
            key: "C".into(),
            time: "4/4".into(),
            upbeat: String::new(),
            tempo: String::new(),
            music: Music::Rests(8),
            movements: vec![],
            files: Files::One,
            paper: Paper::Auto,
            condensed: false,
            concert: false,
        }
    }
}

/// More players than this are easier to write in a file each.
const MANY: usize = 8;
/// More staves than this need the larger paper, and are hidden where empty.
const TALL: usize = 14;

/// How a score of this size is best divided.
pub fn suggested(players: usize, movements: usize) -> Files {
    match (players > MANY, movements > 1) {
        (true, _) => Files::Players,
        (_, true) => Files::Movements,
        _ => Files::One,
    }
}

/// Text as it is, in Typst markup: `[50\% \#1]`.
fn markup(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars() {
        if matches!(c, '\\' | '#' | '[' | ']' | '*' | '_' | '`' | '$' | '@' | '<' | '>' | '/' | '~') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The music of one staff.
fn bars(inst: &Instrument, music: Music, upbeat: &str) -> String {
    match music {
        Music::Rests(n) => format!("{}R*{} |.", if upbeat.is_empty() { String::new() } else { format!("r{upbeat} | ") }, n.max(1)),
        Music::Notes if inst.clefs.len() > 1 || !inst.percussion => "c4 d e f | g1 |.".into(),
        Music::Notes if inst.staff_lines >= 5 => "hh8 hh <hh sn> hh hh hh <hh sn> hh | <cr bd>1 |.".into(),
        Music::Notes => "x4 x x x | x1 |.".into(),
    }
}

/// The `rastrum.toml` of a new project: it pins the version, and lists what
/// `rastrum build` writes.
fn config() -> String {
    format!(
        "[project]
main = \"score.ras\"
output = \"build/\"
rastrum = \"{}\"    # the version of Rastrum it is for

# What `rastrum build` writes: the full score, and a part score for each player.
[layouts.score]

[layouts.parts]
template = \"parts\"
per-player = true
",
        env!("CARGO_PKG_VERSION")
    )
}

impl Setup {
    /// What keeps it from being made, if anything.
    pub fn problem(&self) -> Option<String> {
        if self.players.is_empty() {
            return Some("Add a player first".into());
        }
        let src = self.head("");
        let (_, diags, _) = rastrum_core::parser::parse(&format!("{src}#part(flute)[ {} ]", bars(self.players[0].instrument(), Music::Rests(1), &self.upbeat)));
        diags.into_iter().find(|d| d.is_error()).map(|d| d.message)
    }

    fn info(&self) -> String {
        format!("#set info(title: [{}], composer: [{}])\n", markup(if self.title.trim().is_empty() { "Untitled" } else { &self.title }), markup(&self.composer))
    }

    /// Key, meter, upbeat and tempo.
    fn head(&self, indent: &str) -> String {
        let mut s = String::new();
        let mut line = |name: &str, arg: &str| {
            if !arg.trim().is_empty() {
                s.push_str(&format!("{indent}#{name}({})\n", arg.trim()));
            }
        };
        line("key", &self.key);
        line("meter", &self.time);
        line("partial", &self.upbeat);
        if !self.tempo.trim().is_empty() {
            s.push_str(&format!("{indent}#tempo[{}]\n", markup(&self.tempo)));
        }
        s
    }

    fn staves(&self) -> usize {
        self.players.iter().map(|p| p.instrument().clefs.len()).sum()
    }

    /// How it looks: paper, shared staves and pitch.
    fn look(&self) -> String {
        let (usual, large) = match self.paper {
            Paper::Auto => ("", ""),
            Paper::A4 => ("a4", "a3"),
            Paper::Letter => ("us-letter", "tabloid"),
        };
        let mut s = String::new();
        let tall = self.staves() > TALL;
        if tall && !usual.is_empty() {
            s.push_str(&format!("#set score(page: (paper: \"{large}\"))\n#set part(page: (paper: \"{usual}\"))\n"));
        } else if !usual.is_empty() {
            s.push_str(&format!("#set page(paper: \"{usual}\")\n"));
        }
        if self.condensed {
            s.push_str("#set condense(enabled: true)\n");
        } else if tall {
            s.push_str("#set staves(hide-empty: true)\n");
        }
        if self.concert {
            s.push_str("#transpose(concert)\n");
        }
        s
    }

    /// `#part(flute1, name: "Flute 1", short: "Fl. 1")`. Names are left to
    /// the instrument if they are its own.
    fn part(&self, p: &Player, n: &Names) -> String {
        let i = p.instrument();
        let mut s = format!("#part({}", n.label);
        if n.name != i.name {
            s.push_str(&format!(", name: {}", quoted(&n.name)));
        }
        if n.short != i.short {
            s.push_str(&format!(", short: {}", quoted(&n.short)));
        }
        if rastrum_core::instruments::lookup(rastrum_core::instruments::instrument_of_handle(&n.label)).map(|l| l.id) != Some(i.id) {
            s.push_str(&format!(", instrument: {}", i.id));
        }
        s + ")"
    }

    /// The body of a part, a line for each staff.
    fn body(&self, p: &Player, indent: &str) -> String {
        let i = p.instrument();
        let music = bars(i, self.music, self.upbeat.trim());
        let mut s = String::new();
        if !p.doubles.is_empty() {
            let all: Vec<String> = p.doubles.iter().map(|d| format!("#instrument-change({d})")).collect();
            s.push_str(&format!("{indent}// To change instrument: {}\n", all.join(", ")));
        }
        if i.clefs.len() > 1 {
            i.clefs.iter().for_each(|_| s.push_str(&format!("{indent}#staff[ {music} ]\n")));
        } else {
            s.push_str(&format!("{indent}{music}\n"));
        }
        s
    }

    /// Handles and titles of the movements.
    fn numbered(&self) -> Vec<(String, &str)> {
        let mut out: Vec<(String, &str)> = vec![];
        for m in self.movements.iter().map(|m| m.trim()) {
            let own = slug(m);
            let free = |h: &String| !out.iter().any(|o| o.0 == *h);
            let handle = if free(&own) { own } else { (2..).map(|k| format!("{own}-{k}")).find(free).expect("a free handle") };
            out.push((handle, m));
        }
        out
    }

    /// A movement up to its parts.
    fn movement(&self, handle: &str, title: &str) -> String {
        let title = if title.is_empty() { String::new() } else { format!(", title: {}", quoted(title)) };
        format!("#movement({handle}{title})[\n{}", self.head("  "))
    }

    /// The parts in a movement or a score: `text` gives each one's lines.
    fn parts(&self, first: bool, indent: &str, text: impl Fn(&Player, &Names) -> String) -> String {
        let names = names(&self.players);
        let mut s = String::new();
        for (p, n) in self.players.iter().zip(&names) {
            // Later movements know the players by their labels.
            let head = if first { self.part(p, n) } else { format!("#part({})", n.label) };
            s.push_str(&format!("{indent}{head}[{}]\n", text(p, n)));
        }
        s
    }

    /// Who plays, as in the front matter of a score.
    fn instrumentation(&self) -> String {
        if self.players.len() > 1 { format!("// {}\n", write(&self.players)) } else { String::new() }
    }

    /// The whole score as one text.
    pub fn single(&self) -> String {
        let mut s = format!("{}{}{}", self.instrumentation(), self.info(), self.look());
        let lines = |p: &Player, indent: &str| format!("\n{}{}", self.body(p, &format!("{indent}  ")), indent);
        if self.movements.is_empty() {
            s.push_str(&self.head(""));
            let parts = self.parts(true, "", |p, _| lines(p, ""));
            return format!("{s}\n{parts}");
        }
        for (i, (handle, title)) in self.numbered().iter().enumerate() {
            s.push_str(&format!("\n{}{}]\n", self.movement(handle, title), self.parts(i == 0, "  ", |p, _| lines(p, "  "))));
        }
        s
    }

    /// The files of the score, the main one first: paths in the project's
    /// folder and their texts. For [`Files::One`] the only file.
    pub fn files(&self) -> Vec<(String, String)> {
        if self.files == Files::One {
            return vec![(format!("{}.ras", file_name(&self.title)), self.single())];
        }
        let mut out = vec![("rastrum.toml".to_string(), config())];
        let mut main = format!("{}{}", self.instrumentation(), self.info());
        let look = self.look();
        if !look.is_empty() {
            main.push_str("#include \"house.ras\"\n");
            out.push(("house.ras".into(), format!("// How the score and the parts look.\n{look}")));
        }
        let names = names(&self.players);
        if self.movements.is_empty() {
            // The parts, and what they share.
            main.push_str("#include \"global.ras\"\n\n");
            let mut global = format!("// What every player shares: key, meter, tempo and rehearsal marks.\n{}", self.head(""));
            if let Music::Rests(n) = self.music {
                let upbeat = if self.upbeat.trim().is_empty() { String::new() } else { format!("s{} | ", self.upbeat.trim()) };
                global.push_str(&format!("#global[\n  {upbeat}S*{} |.\n]\n", n.max(1)));
            }
            out.push(("global.ras".into(), global));
            main.push_str(&self.parts(true, "", |_, n| format!(" #include \"parts/{}.ras\" ", n.label)));
            for (p, n) in self.players.iter().zip(&names) {
                out.push((format!("parts/{}.ras", n.label), self.body(p, "")));
            }
        } else {
            for (i, (handle, title)) in self.numbered().iter().enumerate() {
                let k = i + 1;
                if self.files == Files::Players {
                    let parts = self.parts(i == 0, "  ", |_, n| format!(" #include \"parts/{}/{k}.ras\" ", n.label));
                    main.push_str(&format!("\n{}{parts}]\n", self.movement(handle, title)));
                    for (p, n) in self.players.iter().zip(&names) {
                        out.push((format!("parts/{}/{k}.ras", n.label), self.body(p, "")));
                    }
                } else {
                    let file = format!("{k}-{handle}.ras");
                    let parts = self.parts(i == 0, "  ", |p, _| format!("\n{}  ", self.body(p, "    ")));
                    main.push_str(&format!("{}#include \"{file}\"\n", if i == 0 { "\n" } else { "" }));
                    out.push((file, format!("{}{parts}]\n", self.movement(handle, title))));
                }
            }
        }
        out.insert(0, ("score.ras".into(), main));
        out
    }

    /// Whether anyone could share a staff: only winds and brass are condensed.
    pub fn can_condense(&self) -> bool {
        let shared = |p: &Player| matches!(p.instrument().family, Family::Woodwind | Family::Saxophone | Family::Brass);
        self.players.iter().enumerate().any(|(i, p)| shared(p) && self.players[..i].iter().any(|o| o.instrument == p.instrument))
    }

    /// Whether anyone reads other notes than sound, octaves aside.
    pub fn transposes(&self) -> bool {
        self.players.iter().any(|p| p.instrument().transposition.octaves().is_none() && p.instrument().transposing())
    }
}

/// A file or folder name from a title, readable and safe on every system.
pub fn file_name(title: &str) -> String {
    let s: String = title.trim().chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).take(80).collect();
    let s = s.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    if s.is_empty() { "Untitled".into() } else { s }
}

/// The keys to choose from, as `#key` takes them, with their names: by the
/// number of accidentals.
pub fn keys() -> Vec<(String, String)> {
    let circle = [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6, 7, -7];
    let one = |fifths: i32, minor: bool| {
        // Four fifths make a third: the letter and what is before it.
        let at = fifths + if minor { 3 } else { 0 };
        let step = (at * 4).rem_euclid(7) as usize;
        let alter = (at + 1).div_euclid(7);
        let letter = ["C", "D", "E", "F", "G", "A", "B"][step];
        let (code, sign) = match alter {
            0 => ("", ""),
            1 => ("s", "♯"),
            _ => ("f", "♭"),
        };
        let arg = if minor { letter.to_lowercase() } else { letter.to_string() };
        (format!("{arg}{code}"), format!("{letter}{sign} {}", if minor { "minor" } else { "major" }))
    };
    circle.iter().flat_map(|f| [one(*f, false), one(*f, true)]).chain([("none".into(), "No key signature".into())]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ensemble::{read, PRESETS};

    fn check(setup: &Setup, what: &str) -> rastrum_core::Output {
        let files = setup.files();
        let load = |p: &str| files.iter().find(|f| f.0 == p).map(|f| f.1.clone()).ok_or_else(|| format!("no {p}"));
        let main = files[0].1.clone();
        match rastrum_core::engrave_project(&main, &load, &rastrum_core::Options::default()) {
            Ok(o) => {
                assert!(o.diagnostics.iter().all(|d| d.severity == rastrum_core::Severity::Info), "{what}: {:?}\n{main}", o.diagnostics);
                o
            }
            Err(d) => panic!("{what}: {d:?}\n{main}"),
        }
    }

    fn setup(shorthand: &str) -> Setup {
        Setup { title: "A #1 [Test] / 50% *x*".into(), composer: "J. \"X\" \\ Y".into(), players: read(shorthand).players, tempo: "Andante".into(), ..Default::default() }
    }

    #[test]
    fn every_preset_engraves() {
        for p in PRESETS {
            let mut s = setup(p.shorthand);
            s.files = suggested(s.players.len(), 0);
            assert_eq!(s.problem(), None);
            let labels = check(&s, p.title).labels;
            assert_eq!(labels.len(), s.players.len(), "{}", p.title);
        }
    }

    #[test]
    fn every_shape_engraves() {
        let mut s = setup("2(II=picc).0.2.0 - 2.0.0.0 - perc - pf - solo vn - strings(4.3.2.2.1)");
        (s.time, s.upbeat, s.key, s.paper, s.condensed, s.concert) = ("6/8".into(), "8".into(), "bf".into(), Paper::A4, true, true);
        for movements in [vec![], vec!["Allegro".to_string(), "Largo \"e\" mesto".into(), "Allegro".into(), "2nd".into()]] {
            s.movements = movements;
            for files in [Files::One, Files::Players, Files::Movements] {
                for music in [Music::Rests(4), Music::Notes] {
                    s.files = files;
                    s.music = music;
                    if music == Music::Notes {
                        (s.time, s.upbeat) = ("4/4".into(), String::new());
                    } else {
                        (s.time, s.upbeat) = ("6/8".into(), "8".into());
                    }
                    let out = check(&s, &format!("{files:?} {music:?}"));
                    assert_eq!(out.movements.len(), s.movements.len());
                    assert_eq!(out.labels.len(), 14);
                }
            }
        }
    }

    #[test]
    fn small_scores_are_one_file() {
        assert_eq!((suggested(4, 0), suggested(4, 3), suggested(30, 0), suggested(30, 4)), (Files::One, Files::Movements, Files::Players, Files::Players));
        let s = setup("pf");
        assert_eq!(s.files().len(), 1);
        assert_eq!(s.files()[0].0, "A #1 [Test] - 50% -x-.ras");
    }

    #[test]
    fn a_wrong_meter_is_told() {
        let mut s = setup("pf");
        s.time = "4/x".into();
        assert!(s.problem().is_some());
        s.time = "4/4".into();
        s.upbeat = "z".into();
        assert!(s.problem().is_some());
        s.upbeat.clear();
        s.players.clear();
        assert!(s.problem().is_some());
    }

    #[test]
    fn keys_have_their_accidentals() {
        let all = keys();
        let name = |code: &str| all.iter().find(|k| k.0 == code).map(|k| k.1.as_str());
        assert_eq!((name("C"), name("a"), name("Bf"), name("g"), name("fs"), name("Cf"), name("as")), (Some("C major"), Some("A minor"), Some("B♭ major"), Some("G minor"), Some("F♯ minor"), Some("C♭ major"), Some("A♯ minor")));
        for (code, name) in &all {
            let o = rastrum_core::engrave(&format!("#key({code})\n#part(flute)[ R |. ]"), &rastrum_core::Options::default());
            assert!(o.is_ok_and(|o| o.diagnostics.is_empty()), "{name}");
        }
    }
}

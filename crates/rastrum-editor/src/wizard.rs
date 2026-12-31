//! The new score wizard: who plays, chosen from a list or written in the
//! shorthand of orchestras, then what the music starts with, then the files.
//! `rastrum_ide::ensemble` reads the shorthand and `rastrum_ide::project`
//! writes the files; `view::wizard` draws it.

use std::path::{Path, PathBuf};

use iced::widget::operation;
use iced::Task;
use rastrum_core::instruments::{Family, Instrument, INSTRUMENTS};
use rastrum_ide::ensemble::{self, Player, Trouble, PRESETS};
use rastrum_ide::project::{self, Files, Music, Paper, Setup};

use crate::app::FIELD;

pub const TEXT: &str = "wizard-text";
pub const SEARCH: &str = "wizard-search";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Players,
    Music,
    Files,
}

impl Step {
    pub const ALL: [(Step, &'static str); 3] = [(Step::Players, "Players"), (Step::Music, "Music"), (Step::Files, "Layout and files")];
}

#[derive(Clone, Debug)]
pub enum Message {
    Go(Step),
    /// On to the next step, or to create the score.
    Next,
    // The players.
    /// The shorthand as it is typed.
    Text(String),
    Preset(usize),
    Search(String),
    Family(Option<Family>),
    /// An instrument of the list: a new player, or another one for the
    /// player that is asked for.
    Pick(&'static str),
    /// The first instrument found.
    PickFirst,
    Select(usize),
    /// One more like this player.
    Another(usize),
    Remove(usize),
    /// Up, or down.
    Move(usize, bool),
    Sort,
    Clear,
    Solo(bool),
    Name(String),
    /// The next instrument is one the selected player changes to.
    Doubling(bool),
    Undouble(usize),
    // The music.
    Title(String),
    Composer(String),
    Key(String),
    Time(String),
    Upbeat(&'static str),
    Tempo(String),
    Notes(bool),
    Bars(String),
    /// One movement more.
    AddMovement,
    Movement(usize, String),
    RemoveMovement(usize),
    // The files.
    Shape(Files),
    Paper(Paper),
    Condensed(bool),
    Concert(bool),
    FileName(String),
    Place(String),
    Browse,
    Browsed(Option<PathBuf>),
}

/// The upbeats to choose from.
pub const UPBEATS: [(&str, &str); 7] = [("", "None"), ("16", "Sixteenth"), ("8", "Eighth"), ("4", "Quarter"), ("4.", "Dotted quarter"), ("2", "Half"), ("2.", "Dotted half")];

pub struct Wizard {
    pub step: Step,
    pub setup: Setup,
    // The players.
    pub text: String,
    pub notes: Vec<String>,
    pub trouble: Option<Trouble>,
    pub search: String,
    pub family: Option<Family>,
    pub selected: Option<usize>,
    pub doubling: bool,
    // The music.
    pub bars: String,
    // The files.
    /// The shape the user chose; until then it is what suits the score.
    shape: Option<Files>,
    /// What the user called it; until then it is the title.
    name: Option<String>,
    /// The name of the empty file it is for.
    blank: Option<String>,
    place: Option<String>,
    /// The open folder, for a single file.
    root: Option<PathBuf>,
    /// Where projects go.
    projects: PathBuf,
    /// What went wrong writing the files.
    pub problem: Option<String>,
}

impl Wizard {
    /// `blank` is an open file without anything in it: the place of the new
    /// score, unless it becomes a folder.
    pub fn new(root: Option<PathBuf>, projects: PathBuf, blank: Option<&Path>) -> Wizard {
        let mut w = Wizard {
            step: Step::Players,
            setup: Setup::default(),
            text: String::new(),
            notes: vec![],
            trouble: None,
            search: String::new(),
            family: None,
            selected: None,
            doubling: false,
            bars: "8".into(),
            shape: None,
            name: None,
            blank: None,
            place: None,
            root,
            projects,
            problem: None,
        };
        if let Some(f) = blank {
            w.blank = f.file_stem().map(|n| n.to_string_lossy().to_string());
            w.root = f.parent().map(Path::to_path_buf).or(w.root);
        }
        w
    }

    /// The instruments the list shows, those that start as the search does
    /// first.
    pub fn found(&self) -> Vec<&'static Instrument> {
        let plain = |s: &str| s.to_lowercase().replace('♭', "b").replace('♯', "#").replace(['-', '’', '\''], " ");
        let want = plain(self.search.trim());
        let rank = |i: &Instrument| {
            let names = || std::iter::once(plain(i.name)).chain(std::iter::once(plain(i.id))).chain(i.aliases.iter().map(|a| plain(a)));
            if names().any(|n| n.starts_with(&want)) {
                Some(0)
            } else if names().any(|n| n.split(' ').any(|w| w.starts_with(&want))) {
                Some(1)
            } else {
                names().any(|n| n.contains(&want)).then_some(2)
            }
        };
        let mut all: Vec<(i32, &Instrument)> = INSTRUMENTS.iter().filter(|i| i.family != Family::Sketch && self.family.is_none_or(|f| f == i.family)).filter_map(|i| Some((if want.is_empty() { 0 } else { rank(i)? }, i))).collect();
        all.sort_by_key(|(r, _)| *r);
        all.into_iter().map(|(_, i)| i).collect()
    }

    pub fn preset(&self) -> Option<usize> {
        PRESETS.iter().position(|p| p.shorthand == self.text)
    }

    pub fn player(&self) -> Option<&Player> {
        self.setup.players.get(self.selected?)
    }

    fn player_mut(&mut self) -> Option<&mut Player> {
        self.setup.players.get_mut(self.selected?)
    }

    pub fn shape(&self) -> Files {
        self.shape.unwrap_or_else(|| project::suggested(self.setup.players.len(), self.setup.movements.len()))
    }

    /// The name of the file or folder, without `.ras`.
    pub fn name(&self) -> String {
        let titled = !self.setup.title.trim().is_empty();
        let blank = self.blank.clone().filter(|_| self.shape() == Files::One || !titled);
        self.name.clone().or(blank).unwrap_or_else(|| project::file_name(&self.setup.title))
    }

    pub fn place(&self) -> String {
        let usual = || self.root.as_ref().filter(|_| self.shape() == Files::One).unwrap_or(&self.projects).display().to_string();
        self.place.clone().unwrap_or_else(usual)
    }

    /// The score as it is to be written.
    pub fn made(&self) -> Setup {
        let files = self.shape();
        let condensed = self.setup.condensed && self.setup.can_condense();
        let concert = self.setup.concert && self.setup.transposes();
        Setup { files, condensed, concert, ..self.setup.clone() }
    }

    /// The files, by where they go. The main one is first.
    pub fn files(&self) -> Vec<(String, String)> {
        let mut files = self.made().files();
        if self.shape() == Files::One {
            files[0].0 = format!("{}.ras", self.name().trim());
        }
        files
    }

    /// Where the file or folder goes.
    pub fn target(&self) -> Result<PathBuf, String> {
        let (name, place) = (self.name().trim().to_string(), PathBuf::from(self.place().trim()));
        if name.is_empty() || project::file_name(&name) != name {
            return Err("Write a name, without slashes or other signs a file name cannot have".into());
        }
        if !place.is_absolute() {
            return Err("Write the full path of a folder to put it in".into());
        }
        Ok(place.join(if self.shape() == Files::One { format!("{name}.ras") } else { name }))
    }

    /// What keeps a step from being finished.
    pub fn missing(&self, step: Step) -> Option<String> {
        match step {
            Step::Players => match &self.trouble {
                Some(t) => Some(t.message.clone()),
                None => self.setup.players.is_empty().then(|| "Add a player first".into()),
            },
            Step::Music => match (self.setup.music, self.bars.trim().parse::<u32>()) {
                (Music::Rests(_), n) if !matches!(n, Ok(1..=999)) => Some("Write how many bars, from 1 to 999".into()),
                _ => self.setup.problem(),
            },
            Step::Files => self.target().err(),
        }
    }

    /// The first step that is not finished, up to this one.
    pub fn unfinished(&self, upto: Step) -> Option<Step> {
        Step::ALL.iter().map(|(s, _)| *s).take_while(|s| *s as u8 <= upto as u8).find(|s| self.missing(*s).is_some())
    }

    /// The players were changed in the list: say so in the shorthand.
    fn listed(&mut self) {
        self.text = ensemble::write(&self.setup.players);
        self.notes.clear();
        self.trouble = None;
    }

    /// The shorthand was changed: say so in the list. Names given there stay.
    fn read(&mut self, text: String) {
        let r = ensemble::read(&text);
        let mut old = std::mem::replace(&mut self.setup.players, r.players);
        for p in &mut self.setup.players {
            let like = |o: &Player| (o.instrument, o.solo, o.choir) == (p.instrument, p.solo, p.choir);
            if let Some(i) = old.iter().position(like) {
                let o = old.remove(i);
                p.name = p.name.take().or(o.name);
            }
        }
        (self.text, self.notes, self.trouble) = (text, r.notes, r.trouble);
        self.selected = None;
        self.doubling = false;
    }

    fn pick(&mut self, id: &'static str) {
        if self.doubling {
            self.doubling = false;
            if let Some(p) = self.player_mut() {
                if p.instrument != id && !p.doubles.contains(&id) {
                    p.doubles.push(id);
                }
            }
        } else {
            self.selected = Some(ensemble::add(&mut self.setup.players, Player::new(id)));
        }
        self.listed();
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        self.problem = None;
        match m {
            Message::Go(step) => {
                self.step = step;
                self.doubling = false;
                return focus(if step == Step::Players { TEXT } else { FIELD });
            }
            Message::Next => {
                if self.missing(self.step).is_none() {
                    let next = match self.step {
                        Step::Players => Step::Music,
                        _ => Step::Files,
                    };
                    return self.update(Message::Go(next));
                }
            }
            Message::Text(t) => self.read(t),
            Message::Preset(i) => self.read(PRESETS[i].shorthand.into()),
            Message::Search(s) => self.search = s,
            Message::Family(f) => self.family = f,
            Message::Pick(id) => self.pick(id),
            Message::PickFirst => {
                if let Some(i) = self.found().first().filter(|_| !self.search.trim().is_empty()) {
                    self.pick(i.id);
                    self.search.clear();
                }
            }
            Message::Select(i) => {
                self.selected = (self.selected != Some(i)).then_some(i);
                self.doubling = false;
            }
            Message::Another(i) => {
                let like = Player { doubles: vec![], name: None, ..self.setup.players[i].clone() };
                // Beside its like, wherever that was moved to.
                let last = self.setup.players.iter().rposition(|p| (p.instrument, p.solo, p.choir) == (like.instrument, like.solo, like.choir)).unwrap_or(i);
                self.setup.players.insert(last + 1, like);
                self.selected = Some(last + 1);
                self.listed();
            }
            Message::Remove(i) => {
                self.setup.players.remove(i);
                self.selected = None;
                self.doubling = false;
                self.listed();
            }
            Message::Move(i, up) => {
                let to = if up { i.checked_sub(1) } else { Some(i + 1).filter(|t| *t < self.setup.players.len()) };
                if let Some(to) = to {
                    self.setup.players.swap(i, to);
                    self.selected = Some(to);
                    self.listed();
                }
            }
            Message::Sort => {
                ensemble::sort(&mut self.setup.players);
                self.selected = None;
                self.listed();
            }
            Message::Clear => self.read(String::new()),
            Message::Solo(on) => {
                if let Some(p) = self.player_mut() {
                    p.solo = on;
                }
                self.listed();
            }
            Message::Name(n) => {
                if let Some(p) = self.player_mut() {
                    p.name = Some(n).filter(|n| !n.trim().is_empty());
                }
                self.listed();
            }
            Message::Doubling(on) => {
                self.doubling = on;
                return focus(SEARCH);
            }
            Message::Undouble(k) => {
                if let Some(p) = self.player_mut().filter(|p| k < p.doubles.len()) {
                    p.doubles.remove(k);
                }
                self.listed();
            }

            Message::Title(t) => self.setup.title = t,
            Message::Composer(c) => self.setup.composer = c,
            Message::Key(k) => self.setup.key = k,
            Message::Time(t) => self.setup.time = t,
            Message::Upbeat(u) => self.setup.upbeat = u.into(),
            Message::Tempo(t) => self.setup.tempo = t,
            Message::Notes(on) => self.setup.music = if on { Music::Notes } else { Music::Rests(self.bars.trim().parse().unwrap_or(8)) },
            Message::Bars(b) => {
                self.setup.music = Music::Rests(b.trim().parse().unwrap_or(8));
                self.bars = b;
            }
            Message::AddMovement => {
                // The first two together: one alone is no division.
                let n = if self.setup.movements.is_empty() { 2 } else { 1 };
                self.setup.movements.extend(std::iter::repeat_n(String::new(), n));
                let last = self.setup.movements.len() - n;
                return operation::focus(movement_field(last));
            }
            Message::Movement(i, t) => self.setup.movements[i] = t,
            Message::RemoveMovement(i) => {
                self.setup.movements.remove(i);
                if self.setup.movements.len() == 1 {
                    self.setup.movements.clear();
                }
            }

            Message::Shape(f) => self.shape = Some(f),
            Message::Paper(p) => self.setup.paper = p,
            Message::Condensed(on) => self.setup.condensed = on,
            Message::Concert(on) => self.setup.concert = on,
            Message::FileName(n) => self.name = Some(n),
            Message::Place(p) => self.place = Some(p),
            Message::Browse => {
                let mut dialog = rfd::AsyncFileDialog::new().set_title("Folder for the new score");
                if let Some(dir) = Some(PathBuf::from(self.place())).filter(|d| d.is_dir()) {
                    dialog = dialog.set_directory(dir);
                }
                return Task::perform(async move { dialog.pick_folder().await.map(|f| f.path().to_path_buf()) }, Message::Browsed);
            }
            Message::Browsed(f) => self.place = f.map(|f| f.display().to_string()).or(self.place.take()),
        }
        Task::none()
    }
}

pub fn movement_field(i: usize) -> iced::advanced::widget::Id {
    iced::advanced::widget::Id::from(format!("wizard-movement-{i}"))
}

pub fn focus(id: &'static str) -> Task<Message> {
    operation::focus(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wizard() -> Wizard {
        Wizard::new(None, std::env::temp_dir(), None)
    }

    fn after(w: &mut Wizard, all: impl IntoIterator<Item = Message>) {
        all.into_iter().for_each(|m| drop(w.update(m)));
    }

    fn who(w: &Wizard) -> Vec<&str> {
        w.setup.players.iter().map(|p| p.instrument).collect()
    }

    #[test]
    fn the_list_and_the_shorthand_say_the_same() {
        let mut w = wizard();
        after(&mut w, ["viola", "flute", "cello", "violin", "violin"].map(Message::Pick));
        assert_eq!(who(&w), ["flute", "violin", "violin", "viola", "cello"], "in score order");
        assert_eq!(who(&w), ensemble::read(&w.text).players.iter().map(|p| p.instrument).collect::<Vec<_>>(), "{}", w.text);
        after(&mut w, [Message::Select(0), Message::Another(0), Message::Doubling(true), Message::Pick("piccolo")]);
        assert_eq!((w.setup.players.len(), w.selected), (6, Some(1)));
        assert_eq!(w.player().unwrap().doubles, ["piccolo"]);
        assert_eq!(ensemble::read(&w.text).players[1].doubles, ["piccolo"], "{}", w.text);
        after(&mut w, [Message::Undouble(0), Message::Remove(0)]);
        assert_eq!(who(&w), ["flute", "violin", "violin", "viola", "cello"]);
        after(&mut w, [Message::Text("2.2.x".into())]);
        assert!(w.trouble.is_some() && w.missing(Step::Players).is_some());
        after(&mut w, [Message::Text("SATB".into()), Message::Next]);
        assert_eq!((who(&w).len(), w.step), (4, Step::Music));
    }

    #[test]
    fn names_outlive_the_shorthand() {
        let mut w = wizard();
        after(&mut w, [Message::Text("vn.vc".into()), Message::Select(1), Message::Name("Low strings".into()), Message::Text("vn.vc.pf".into())]);
        assert_eq!(w.setup.players[1].name.as_deref(), Some("Low strings"));
    }

    #[test]
    fn searching_finds_instruments_by_any_name() {
        let mut w = wizard();
        for (search, first) in [("vio", "violin"), ("cor ang", "english-horn"), ("bass cl", "bass-clarinet"), ("clarinet in a", "clarinet-a")] {
            after(&mut w, [Message::Search(search.into())]);
            assert_eq!(w.found().first().map(|i| i.id), Some(first), "{search}");
        }
        after(&mut w, [Message::Search("trum".into()), Message::PickFirst]);
        assert_eq!((who(&w), w.search.as_str()), (vec!["trumpet"], ""));
        after(&mut w, [Message::Family(Some(Family::Voice))]);
        assert!(w.found().iter().all(|i| i.family == Family::Voice) && !w.found().is_empty());
    }

    #[test]
    fn the_files_suit_the_score_until_chosen() {
        // A full path starts with a drive on Windows.
        let at = |path: &str| PathBuf::from(if cfg!(windows) { format!("C:{path}") } else { path.into() });
        let mut w = Wizard::new(Some(at("/open")), at("/projects"), None);
        after(&mut w, [Message::Text("pf".into()), Message::Title("Song: 1".into())]);
        assert_eq!((w.shape(), w.target()), (Files::One, Ok(at("/open/Song- 1.ras"))));
        after(&mut w, [Message::AddMovement]);
        assert_eq!((w.shape(), w.target()), (Files::Movements, Ok(at("/projects/Song- 1"))));
        after(&mut w, [Message::Text("2222 2200 timp str".into())]);
        assert_eq!(w.shape(), Files::Players);
        after(&mut w, [Message::RemoveMovement(0), Message::Shape(Files::One), Message::FileName("a/b".into())]);
        assert!(w.setup.movements.is_empty() && w.target().is_err());
        after(&mut w, [Message::FileName("b".into()), Message::Place("near".into())]);
        assert!(w.target().is_err());
        assert_eq!(Wizard::new(None, at("/p"), Some(&at("/x/empty.ras"))).target(), Ok(at("/x/empty.ras")));
        let mut w = Wizard::new(None, at("/p"), Some(&at("/x/empty.ras")));
        after(&mut w, [Message::Title("Trio".into()), Message::Shape(Files::Players)]);
        assert_eq!(w.target(), Ok(at("/p/Trio")));
    }

    #[test]
    fn steps_wait_for_what_is_missing() {
        let mut w = wizard();
        after(&mut w, [Message::Next]);
        assert_eq!((w.step, w.unfinished(Step::Files)), (Step::Players, Some(Step::Players)));
        after(&mut w, [Message::Text("pf".into()), Message::Next, Message::Time("4/5".into()), Message::Next]);
        assert_eq!(w.step, Step::Music, "4/5 is no meter");
        after(&mut w, [Message::Time("3/4".into()), Message::Bars("x".into()), Message::Next]);
        assert_eq!(w.step, Step::Music);
        after(&mut w, [Message::Bars("12".into()), Message::Next]);
        assert_eq!((w.step, w.made().music), (Step::Files, Music::Rests(12)));
        assert!(w.files()[0].1.contains("R*12"));
    }
}

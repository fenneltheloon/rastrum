//! The setup window: the choices of `install.sh`, for an editor that was
//! installed from a download. It opens the first time the editor runs, and
//! from the Help menu.

use std::path::PathBuf;

use iced::Task;
use rastrum_install::editors::{self, EditorId, Found};
use rastrum_install::env::Env;
use rastrum_install::exec::{self, Event, Outcome};
use rastrum_install::fonts::{self, Language, MusicFont};
use rastrum_install::plan::{self, Options, Plan, TypstInfo, TypstSource};

/// Whether this editor came with the files to install.
pub fn available() -> bool {
    crate::bundle::dir().is_some()
}

#[derive(Clone, Debug)]
pub enum Message {
    Command(bool),
    Typst(TypstSource),
    /// Where `rastrum` goes.
    Folder(String),
    Browse,
    Browsed(Option<PathBuf>),
    Package(bool),
    Language(usize, bool),
    MusicFont(usize, bool),
    Editor(usize, bool),
    Install,
    Progress(Step),
}

/// `exec::Event`, which cannot be cloned.
#[derive(Clone, Debug)]
pub enum Step {
    Start(usize),
    Line(String),
    Finish(usize, Outcome),
    AllDone,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Waiting,
    Running,
    Finished(Outcome),
}

/// The plan being carried out.
pub struct Run {
    pub plan: Plan,
    pub statuses: Vec<Status>,
    pub log: Vec<String>,
    pub done: bool,
}

impl Run {
    pub fn failed(&self) -> usize {
        self.statuses.iter().filter(|s| matches!(s, Status::Finished(Outcome::Failed(_)))).count()
    }
}

pub struct SetUp {
    env: Option<Env>,
    pub typst: TypstInfo,
    pub command: bool,
    pub source: TypstSource,
    /// The folder `rastrum` itself goes in.
    pub folder: String,
    pub package: bool,
    pub languages: Vec<(&'static Language, bool, bool)>,
    pub music_fonts: Vec<(&'static MusicFont, bool)>,
    pub editors: Vec<(Found, bool)>,
    pub run: Option<Run>,
    pub problem: Option<String>,
}

impl SetUp {
    pub fn new() -> SetUp {
        let env = crate::bundle::dir().and_then(|b| Env::bundled(b).ok());
        let typst = env.as_ref().map(TypstInfo::detect).unwrap_or_default();
        let detected: Vec<&str> = fonts::detect().iter().map(|l| l.key).collect();
        SetUp {
            command: true,
            source: TypstSource::Embedded,
            folder: env.as_ref().map(|e| e.default_bin().display().to_string()).unwrap_or_default(),
            package: true,
            languages: fonts::LANGUAGES.iter().map(|l| (l, detected.contains(&l.key), detected.contains(&l.key))).collect(),
            music_fonts: fonts::MUSIC_FONTS.iter().map(|m| (m, false)).collect(),
            editors: env.iter().flat_map(editors::detect).map(|f| { let on = f.found.is_some(); (f, on) }).collect(),
            run: None,
            problem: None,
            typst,
            env,
        }
    }

    pub fn is_running(&self) -> bool {
        self.run.as_ref().is_some_and(|r| !r.done)
    }

    /// The megabytes the chosen fonts are.
    pub fn download(&self) -> u64 {
        let languages: Vec<_> = self.chosen_languages();
        fonts::language_packs(&languages).iter().map(|p| p.size()).sum::<u64>() + self.music_fonts.iter().filter(|(_, on)| *on).map(|(m, _)| m.pack.size()).sum::<u64>()
    }

    fn chosen_languages(&self) -> Vec<&'static Language> {
        self.languages.iter().filter(|(_, on, _)| *on).map(|(l, ..)| *l).collect()
    }

    fn plan(&self, env: &Env) -> Result<Plan, String> {
        let bin = PathBuf::from(self.folder.trim());
        if self.command && !bin.is_absolute() {
            return Err("Write the full path of a folder for the rastrum command.".into());
        }
        let options = Options {
            build: self.command,
            typst: self.source,
            root: None,
            bin: Some(bin),
            typst_package: self.package,
            // Both come with the editor.
            rebuild_plugin: false,
            docs: false,
            compile: false,
            desktop_editor: false,
            languages: self.chosen_languages(),
            music_fonts: self.music_fonts.iter().filter(|(_, on)| *on).map(|(m, _)| *m).collect(),
            editors: self.editors.iter().filter(|(_, on)| *on).map(|(f, _)| f.id).collect::<Vec<EditorId>>(),
        };
        Ok(plan::build(env, &options, &self.typst))
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        self.problem = None;
        match m {
            Message::Command(on) => self.command = on,
            Message::Typst(t) => self.source = t,
            Message::Folder(f) => self.folder = f,
            Message::Browse => {
                let dialog = rfd::AsyncFileDialog::new().set_title("Folder for the rastrum command");
                return Task::perform(async move { dialog.pick_folder().await.map(|f| f.path().to_path_buf()) }, Message::Browsed);
            }
            Message::Browsed(f) => self.folder = f.map_or(std::mem::take(&mut self.folder), |f| f.display().to_string()),
            Message::Package(on) => self.package = on,
            Message::Language(i, on) => self.languages[i].1 = on,
            Message::MusicFont(i, on) => self.music_fonts[i].1 = on,
            Message::Editor(i, on) => self.editors[i].1 = on,
            Message::Install => {
                if self.is_running() {
                    return Task::none();
                }
                let Some(env) = self.env.clone() else { return Task::none() };
                let plan = match self.plan(&env) {
                    Ok(p) => p,
                    Err(e) => {
                        self.problem = Some(e);
                        return Task::none();
                    }
                };
                self.run = Some(Run { statuses: vec![Status::Waiting; plan.steps.len()], plan: plan.clone(), log: vec![], done: false });
                let (tx, rx) = iced::futures::channel::mpsc::unbounded();
                std::thread::spawn(move || {
                    exec::run_plan(&env, &plan, &|e| {
                        let _ = tx.unbounded_send(match e {
                            Event::Start(i) => Step::Start(i),
                            Event::Line(l) => Step::Line(l),
                            Event::Finish(i, o) => Step::Finish(i, o),
                            Event::AllDone => Step::AllDone,
                        });
                    });
                });
                return Task::run(rx, Message::Progress);
            }
            Message::Progress(step) => {
                let Some(run) = &mut self.run else { return Task::none() };
                match step {
                    Step::Start(i) => run.statuses[i] = Status::Running,
                    Step::Line(l) => {
                        run.log.push(l);
                        if run.log.len() > 500 {
                            run.log.drain(..100);
                        }
                    }
                    Step::Finish(i, o) => run.statuses[i] = Status::Finished(o),
                    Step::AllDone => run.done = true,
                }
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every choice `install.sh` offers a user is here too.
    #[test]
    fn has_the_choices_of_install_sh() {
        let bundle = std::env::temp_dir();
        let env = Env::bundled(bundle).unwrap();
        let mut s = SetUp::new();
        s.env = Some(env.clone());
        s.editors = editors::detect(&env).into_iter().map(|f| (f, true)).collect();
        assert_eq!((s.languages.len(), s.music_fonts.len(), s.editors.len()), (fonts::LANGUAGES.len(), fonts::MUSIC_FONTS.len(), editors::ALL.len()));
        let _ = s.update(Message::Folder("bin".into()));
        assert!(s.plan(&env).is_err(), "a relative folder depends on where the editor started");
        let _ = s.update(Message::Folder(std::env::temp_dir().join("bin").display().to_string()));
        let _ = s.update(Message::MusicFont(0, true));
        let titles: Vec<String> = s.plan(&env).unwrap().steps.into_iter().map(|s| s.title).collect();
        assert!(titles.iter().any(|t| t == "Install rastrum"), "{titles:?}");
        assert!(titles.iter().any(|t| t.contains(fonts::MUSIC_FONTS[0].pack.family)), "{titles:?}");
        assert!(titles.iter().any(|t| t.contains("@local/rastrum")), "{titles:?}");
        assert!(titles.iter().any(|t| t.starts_with("Neovim")), "{titles:?}");
        let _ = s.update(Message::Command(false));
        assert!(!s.plan(&env).unwrap().steps.iter().any(|s| s.title == "Install rastrum"));
    }
}

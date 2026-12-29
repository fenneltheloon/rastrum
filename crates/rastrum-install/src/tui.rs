//! The interactive installer: choose options and editors, review the steps,
//! watch them run, and read what is left to do by hand.

use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event as TermEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Gauge, List, ListItem, ListState, Padding, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use rastrum_install::editors::Found;
use rastrum_install::env::{self, Env};
use rastrum_install::exec::{self, Event, Outcome};
use rastrum_install::fonts::{self, BuiltIn, Language, MusicFont};
use rastrum_install::plan::{self, Options, Plan, TypstInfo, TypstSource};
use rastrum_install::release;

const ACCENT: Color = Color::Cyan;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Options,
    Languages,
    MusicFonts,
    Editors,
    Review,
    Running,
    Done,
}

/// The rows of the options screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Build,
    Source,
    Typst,
    Package,
    Plugin,
    Desktop,
    Docs,
}

const ROWS: [Row; 7] = [Row::Build, Row::Source, Row::Typst, Row::Package, Row::Plugin, Row::Desktop, Row::Docs];

#[derive(Clone)]
enum Status {
    Waiting,
    Running,
    Finished(Outcome),
}

struct App {
    env: Env,
    options: Options,
    typst: TypstInfo,
    has_cargo: bool,
    languages: Vec<(&'static Language, bool)>,
    music_fonts: Vec<(&'static MusicFont, bool)>,
    /// The languages this computer is set to.
    detected: Vec<&'static str>,
    editors: Vec<(Found, bool)>,
    screen: Screen,
    list: ListState,
    plan: Plan,
    statuses: Vec<Status>,
    log: Vec<String>,
    rx: Option<Receiver<Event>>,
    finished: bool,
    message: Option<String>,
    quit: bool,
}

pub fn run(env: Env, mut options: Options, typst: TypstInfo, found: Vec<Found>) -> Result<ExitCode, String> {
    if options.typst == TypstSource::System && typst.system_problem().is_some() {
        options.typst = TypstSource::Embedded;
    }
    options.compile |= release::system().is_none();
    let editors = found.into_iter().map(|f| {
        let on = options.editors.contains(&f.id);
        (f, on)
    });
    let mut app = App {
        env,
        editors: editors.collect(),
        languages: fonts::LANGUAGES.iter().map(|l| (l, options.languages.iter().any(|o| o.key == l.key))).collect(),
        music_fonts: fonts::MUSIC_FONTS.iter().map(|m| (m, options.music_fonts.iter().any(|o| o.key == m.key))).collect(),
        detected: fonts::detect().iter().map(|l| l.key).collect(),
        options,
        typst,
        has_cargo: env::which("cargo").is_some(),
        screen: Screen::Options,
        list: ListState::default().with_selected(Some(0)),
        plan: Plan::default(),
        statuses: Vec::new(),
        log: Vec::new(),
        rx: None,
        finished: false,
        message: None,
        quit: false,
    };

    let mut terminal = ratatui::init();
    let result = app.event_loop(&mut terminal);
    ratatui::restore();
    result.map_err(|e| e.to_string())?;

    // Leave a record in the terminal once the interface is gone.
    if app.screen == Screen::Done || app.finished {
        let failed = app.failures();
        for (i, step) in app.plan.steps.iter().enumerate() {
            let (mark, extra) = match &app.statuses[i] {
                Status::Finished(Outcome::Done) => ("✓", String::new()),
                Status::Finished(Outcome::Kept(why)) => ("✓", format!(" ({why})")),
                Status::Finished(Outcome::Skipped) => ("–", " (skipped)".into()),
                Status::Finished(Outcome::Failed(e)) => ("✗", format!(": {e}")),
                _ => ("○", String::new()),
            };
            println!("{mark} {}{extra}", step.title);
        }
        crate::print_notes(&app.plan);
        if failed > 0 {
            eprintln!("\n{failed} step(s) failed.");
            return Ok(ExitCode::FAILURE);
        }
        println!("\nRastrum is installed.");
    } else {
        println!("Installer closed: nothing was changed.");
    }
    Ok(ExitCode::SUCCESS)
}

fn toggle_all<T>(rows: &mut [(T, bool)]) {
    let all = rows.iter().all(|(_, on)| *on);
    for (_, on) in rows {
        *on = !all;
    }
}

fn chosen<T: Copy>(rows: &[(T, bool)]) -> Vec<T> {
    rows.iter().filter(|(_, on)| *on).map(|(t, _)| *t).collect()
}

/// `Music fonts (2 chosen, 1.4 MB)`.
fn count_title(what: &str, count: usize, size: u64) -> String {
    match count {
        0 => format!("{what} (none chosen)"),
        _ => format!("{what} ({count} chosen, {})", fonts::megabytes(size)),
    }
}

impl App {
    fn event_loop(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        while !self.quit {
            self.drain();
            terminal.draw(|f| self.draw(f))?;
            if event::poll(Duration::from_millis(50))? {
                if let TermEvent::Key(key) = event::read()? {
                    if key.kind == KeyEventKind::Press {
                        self.key(key);
                    }
                }
            }
        }
        Ok(())
    }

    fn failures(&self) -> usize {
        self.statuses.iter().filter(|s| matches!(s, Status::Finished(Outcome::Failed(_)))).count()
    }

    fn drain(&mut self) {
        let Some(rx) = &self.rx else { return };
        while let Ok(event) = rx.try_recv() {
            match event {
                Event::Start(i) => {
                    self.statuses[i] = Status::Running;
                    self.log.push(format!("── {}", self.plan.steps[i].title));
                }
                Event::Line(l) => self.log.push(l),
                Event::Finish(i, o) => {
                    if let Outcome::Failed(e) = &o {
                        self.log.push(format!("✗ {e}"));
                    }
                    self.statuses[i] = Status::Finished(o);
                }
                Event::AllDone => {
                    self.finished = true;
                    self.log.push("── finished".into());
                }
            }
            if self.log.len() > 2000 {
                self.log.drain(..500);
            }
        }
    }

    // ---- input ----

    fn key(&mut self, key: KeyEvent) {
        self.message = None;
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        let len = self.list_len();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.list.select(Some(self.selected().saturating_sub(1))),
            KeyCode::Down | KeyCode::Char('j') => self.list.select(Some((self.selected() + 1).min(len.saturating_sub(1)))),
            KeyCode::Home | KeyCode::Char('g') => self.list.select(Some(0)),
            KeyCode::End | KeyCode::Char('G') => self.list.select(Some(len.saturating_sub(1))),
            KeyCode::PageUp => self.list.select(Some(self.selected().saturating_sub(10))),
            KeyCode::PageDown => self.list.select(Some((self.selected() + 10).min(len.saturating_sub(1)))),
            KeyCode::Char(' ') | KeyCode::Char('x') => self.toggle(),
            KeyCode::Left | KeyCode::Right | KeyCode::Char('h') | KeyCode::Char('l') if self.screen == Screen::Options => self.toggle(),
            KeyCode::Char('a') => match self.screen {
                Screen::Languages => toggle_all(&mut self.languages),
                Screen::MusicFonts => toggle_all(&mut self.music_fonts),
                Screen::Editors => toggle_all(&mut self.editors),
                _ => {}
            },
            KeyCode::Char('d') if self.screen == Screen::Languages => {
                for (l, on) in &mut self.languages {
                    *on = self.detected.contains(&l.key);
                }
            }
            KeyCode::Char('d') if self.screen == Screen::Editors => {
                for (f, on) in &mut self.editors {
                    *on = f.found.is_some();
                }
            }
            KeyCode::Enter | KeyCode::Tab => self.next(),
            KeyCode::Esc | KeyCode::Backspace | KeyCode::BackTab | KeyCode::Char('b') => self.back(),
            KeyCode::Char('q') => match self.screen {
                Screen::Running if !self.finished => self.message = Some("Wait for the installation to finish (Ctrl+C stops it).".into()),
                _ => self.quit = true,
            },
            _ => {}
        }
    }

    fn selected(&self) -> usize {
        self.list.selected().unwrap_or(0)
    }

    fn list_len(&self) -> usize {
        match self.screen {
            Screen::Options => ROWS.len(),
            Screen::Languages => self.languages.len(),
            Screen::MusicFonts => self.music_fonts.len(),
            Screen::Editors => self.editors.len(),
            Screen::Review | Screen::Running => self.plan.steps.len(),
            Screen::Done => 0,
        }
    }

    fn toggle(&mut self) {
        let i = self.selected();
        match self.screen {
            Screen::Options => match ROWS[i] {
                Row::Build => self.options.build = !self.options.build,
                Row::Source => {
                    let compile = !self.options.compile;
                    if compile && !self.has_cargo {
                        self.message = Some("Compiling needs Rust's cargo, which was not found. Install Rust from https://rustup.rs first.".into());
                    } else if !compile && release::system().is_none() {
                        self.message = Some("Releases have no finished programs for this system.".into());
                    } else {
                        self.options.compile = compile;
                        // It would not be in a downloaded rastrum.
                        self.options.rebuild_plugin &= compile;
                    }
                }
                Row::Typst => match (self.options.typst, self.typst.system_problem()) {
                    (TypstSource::System, _) => self.options.typst = TypstSource::Embedded,
                    (TypstSource::Embedded, None) => self.options.typst = TypstSource::System,
                    (TypstSource::Embedded, Some(why)) => self.message = Some(format!("Your Typst cannot be used: {why}.")),
                },
                Row::Package => self.options.typst_package = !self.options.typst_package,
                Row::Plugin if !self.options.rebuild_plugin && !self.has_cargo => {
                    self.message = Some("This needs Rust's cargo, which was not found. Install Rust from https://rustup.rs first.".into());
                }
                Row::Plugin => {
                    self.options.rebuild_plugin = !self.options.rebuild_plugin;
                    self.options.compile |= self.options.rebuild_plugin;
                }
                Row::Desktop => self.options.desktop_editor = !self.options.desktop_editor,
                Row::Docs => self.options.docs = !self.options.docs,
            },
            Screen::Languages => {
                if let Some((_, on)) = self.languages.get_mut(i) {
                    *on = !*on;
                }
            }
            Screen::MusicFonts => {
                if let Some((_, on)) = self.music_fonts.get_mut(i) {
                    *on = !*on;
                }
            }
            Screen::Editors => {
                if let Some((_, on)) = self.editors.get_mut(i) {
                    *on = !*on;
                }
            }
            _ => {}
        }
    }

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        // The language list is long: start at the first one chosen.
        let first = match screen {
            Screen::Languages => self.languages.iter().position(|(_, on)| *on).unwrap_or(0),
            _ => 0,
        };
        self.list = ListState::default().with_selected(Some(first));
    }

    fn next(&mut self) {
        match self.screen {
            Screen::Options => self.go(Screen::Languages),
            Screen::Languages => self.go(Screen::MusicFonts),
            Screen::MusicFonts => self.go(Screen::Editors),
            Screen::Editors => {
                self.options.editors = self.editors.iter().filter(|(_, on)| *on).map(|(f, _)| f.id).collect();
                self.options.languages = chosen(&self.languages);
                self.options.music_fonts = chosen(&self.music_fonts);
                self.plan = plan::build(&self.env, &self.options, &self.typst);
                self.go(Screen::Review);
            }
            Screen::Review => {
                if self.plan.steps.is_empty() {
                    self.message = Some("Nothing to do: go back and choose something to install.".into());
                    return;
                }
                self.start();
                self.go(Screen::Running);
            }
            Screen::Running if self.finished => self.go(Screen::Done),
            Screen::Running => {}
            Screen::Done => self.quit = true,
        }
    }

    fn back(&mut self) {
        match self.screen {
            Screen::Languages => self.go(Screen::Options),
            Screen::MusicFonts => self.go(Screen::Languages),
            Screen::Editors => self.go(Screen::MusicFonts),
            Screen::Review => self.go(Screen::Editors),
            Screen::Done => self.go(Screen::Running),
            _ => {}
        }
    }

    fn start(&mut self) {
        self.statuses = vec![Status::Waiting; self.plan.steps.len()];
        let (tx, rx) = mpsc::channel();
        let env = self.env.clone();
        let plan = self.plan.clone();
        std::thread::spawn(move || {
            exec::run_plan(&env, &plan, &|e| {
                let _ = tx.send(e);
            })
        });
        self.rx = Some(rx);
    }

    // ---- drawing ----

    fn draw(&mut self, f: &mut Frame) {
        // Short lists sit at the top with their description under them;
        // the review, the log and the next steps take the whole screen.
        let body_height = match self.screen {
            Screen::Options => Constraint::Length(ROWS.len() as u16 + 2),
            Screen::MusicFonts => Constraint::Length((fonts::BUILT_IN_MUSIC.len() + self.music_fonts.len()) as u16 + 2),
            Screen::Editors => Constraint::Length(self.editors.len() as u16 + 2),
            _ => Constraint::Fill(1),
        };
        let [header, body, help, _, footer] = Layout::vertical([
            Constraint::Length(3),
            body_height,
            Constraint::Length(self.help_height()),
            Constraint::Fill(0),
            Constraint::Length(1),
        ])
        .areas(f.area());
        self.draw_header(f, header);
        match self.screen {
            Screen::Options => self.draw_options(f, body),
            Screen::Languages => self.draw_languages(f, body),
            Screen::MusicFonts => self.draw_music_fonts(f, body),
            Screen::Editors => self.draw_editors(f, body),
            Screen::Review => self.draw_review(f, body),
            Screen::Running => self.draw_running(f, body),
            Screen::Done => self.draw_done(f, body),
        }
        self.draw_help(f, help);
        self.draw_footer(f, footer);
    }

    fn help_height(&self) -> u16 {
        match self.screen {
            Screen::Done => 0,
            Screen::Running => 3,
            _ => 5,
        }
    }

    fn draw_header(&self, f: &mut Frame, area: Rect) {
        let steps = ["Options", "Languages", "Music fonts", "Editors", "Review", "Install", "Next steps"];
        let current = match self.screen {
            Screen::Options => 0,
            Screen::Languages => 1,
            Screen::MusicFonts => 2,
            Screen::Editors => 3,
            Screen::Review => 4,
            Screen::Running => 5,
            Screen::Done => 6,
        };
        let title = Line::from(vec![
            Span::styled(" 𝄞 Rastrum installer ", Style::new().fg(Color::Black).bg(ACCENT).bold()),
            Span::styled(format!("  from {}", self.env.show(&self.env.repo)), Style::new().dark_gray()),
        ]);
        let mut spans = vec![Span::raw(" ")];
        for (i, s) in steps.iter().enumerate() {
            let style = if i == current {
                Style::new().fg(ACCENT).bold()
            } else if i < current {
                Style::new().fg(Color::Green)
            } else {
                Style::new().dark_gray()
            };
            spans.push(Span::styled(*s, style));
            if i + 1 < steps.len() {
                spans.push(Span::styled(" › ", Style::new().dark_gray()));
            }
        }
        let text = vec![title, Line::from(spans)];
        f.render_widget(Paragraph::new(text).block(Block::new().padding(Padding::top(0))), area);
    }

    fn panel(title: impl std::fmt::Display) -> Block<'static> {
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().dark_gray())
            .title(Span::styled(format!(" {title} "), Style::new().fg(ACCENT).bold()))
            .padding(Padding::horizontal(1))
    }

    fn checkbox(on: bool) -> Span<'static> {
        if on {
            Span::styled("[x] ", Style::new().fg(Color::Green).bold())
        } else {
            Span::styled("[ ] ", Style::new().dark_gray())
        }
    }

    fn highlight() -> Style {
        Style::new().bg(Color::DarkGray).add_modifier(Modifier::BOLD)
    }

    fn draw_options(&mut self, f: &mut Frame, area: Rect) {
        let o = &self.options;
        let install_to = match &o.root {
            Some(r) => format!("{}/bin", self.env.show(r)),
            None => self.env.show(&self.env.default_bin()),
        };
        let radio = |on: bool, label: &str, enabled: bool| -> Vec<Span<'static>> {
            let mark = if on { "(•) " } else { "( ) " };
            let style = if !enabled {
                Style::new().dark_gray()
            } else if on {
                Style::new().fg(Color::Green).bold()
            } else {
                Style::new()
            };
            vec![Span::styled(mark, style), Span::styled(label.to_string(), style)]
        };
        let choice = |title: &'static str, first: Vec<Span<'static>>, second: Vec<Span<'static>>| {
            let mut spans = vec![Span::raw(title)];
            spans.extend(first);
            spans.push(Span::raw("   "));
            spans.extend(second);
            ListItem::new(Line::from(spans))
        };
        let programs = o.build || o.desktop_editor;
        let source = choice(
            "    Programs: ",
            radio(!o.compile, "download the latest release", programs && release::system().is_some()),
            radio(o.compile, "compile this checkout", programs && self.has_cargo),
        );
        let system_label = match &self.typst.system {
            Some((_, v)) => format!("my Typst ({v})"),
            None => "my Typst".into(),
        };
        let typst = choice(
            "    Typst:    ",
            radio(o.typst == TypstSource::Embedded, "built in", o.build),
            radio(o.typst == TypstSource::System, &system_label, o.build && self.typst.system_problem().is_none()),
        );
        let items = vec![
            ListItem::new(Line::from(vec![
                Self::checkbox(o.build),
                Span::raw("Install the "),
                Span::styled("rastrum", Style::new().bold()),
                Span::raw(format!(" command  → {install_to}")),
            ])),
            source,
            typst,
            ListItem::new(Line::from(vec![Self::checkbox(o.typst_package), Span::raw("Install the Typst package as @local/rastrum")])),
            ListItem::new(Line::from(vec![Self::checkbox(o.rebuild_plugin), Span::raw("Rebuild the engraver plugin (WebAssembly) first")])),
            ListItem::new(Line::from(vec![Self::checkbox(o.desktop_editor), Span::raw("Install the desktop editor")])),
            ListItem::new(Line::from(vec![Self::checkbox(o.docs), Span::raw("Install the documentation for reading offline")])),
        ];
        let list = List::new(items).block(Self::panel("What to install")).highlight_style(Self::highlight()).highlight_symbol("› ");
        f.render_stateful_widget(list, area, &mut self.list);
    }

    /// A font screen's panel, with the fonts in the binary at its top: they
    /// stay in sight and cannot be chosen. Returns the room left for the list.
    fn draw_built_in(f: &mut Frame, area: Rect, title: String, built_in: &[BuiltIn]) -> Rect {
        let panel = Self::panel(title);
        let [top, rest] = Layout::vertical([Constraint::Length(built_in.len() as u16), Constraint::Fill(1)]).areas(panel.inner(area));
        f.render_widget(panel, area);
        let lines: Vec<Line> = built_in
            .iter()
            .map(|b| {
                Line::from(vec![
                    Span::styled("   ✓  ", Style::new().fg(Color::Green)),
                    Span::styled(format!("{:<24}{:<30} ", b.covers, b.family), Style::new().dark_gray()),
                    Span::styled("built in", Style::new().fg(Color::Green)),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), top);
        rest
    }

    fn draw_languages(&mut self, f: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .languages
            .iter()
            .map(|(l, on)| {
                let mut spans = vec![
                    Self::checkbox(*on),
                    Span::raw(format!("{:<24}", l.name)),
                    Span::styled(format!("{:<30} {:>8}", l.font.family, fonts::megabytes(l.font.size())), Style::new().dark_gray()),
                ];
                if self.detected.contains(&l.key) {
                    spans.push(Span::styled("  your system", Style::new().fg(Color::Green)));
                }
                ListItem::new(Line::from(spans))
            })
            .collect();
        let languages = chosen(&self.languages);
        // Languages can share a font, which is downloaded once.
        let size = fonts::language_packs(&languages).iter().map(|p| p.size()).sum();
        let area = Self::draw_built_in(f, area, count_title("Languages in your scores", languages.len(), size), &fonts::BUILT_IN_TEXT);
        let list = List::new(items).highlight_style(Self::highlight()).highlight_symbol("› ");
        f.render_stateful_widget(list, area, &mut self.list);
    }

    fn draw_music_fonts(&mut self, f: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .music_fonts
            .iter()
            .map(|(m, on)| {
                ListItem::new(Line::from(vec![
                    Self::checkbox(*on),
                    Span::raw(format!("{:<24}", m.name)),
                    Span::styled(format!("{:>8}", fonts::megabytes(m.pack.size())), Style::new().dark_gray()),
                ]))
            })
            .collect();
        let fonts = chosen(&self.music_fonts);
        let size = fonts.iter().map(|m| m.pack.size()).sum();
        let area = Self::draw_built_in(f, area, count_title("Music fonts", fonts.len(), size), &fonts::BUILT_IN_MUSIC);
        let list = List::new(items).highlight_style(Self::highlight()).highlight_symbol("› ");
        f.render_stateful_widget(list, area, &mut self.list);
    }

    fn draw_editors(&mut self, f: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .editors
            .iter()
            .map(|(found, on)| {
                let (where_, style) = match &found.found {
                    Some(w) => (format!("found: {w}"), Style::new().fg(Color::Green)),
                    None => ("not found".to_string(), Style::new().dark_gray()),
                };
                ListItem::new(Line::from(vec![
                    Self::checkbox(*on),
                    Span::raw(format!("{:<32}", found.id.name())),
                    Span::styled(where_, style),
                ]))
            })
            .collect();
        let count = self.editors.iter().filter(|(_, on)| *on).count();
        let list = List::new(items)
            .block(Self::panel(format!("Editors to set up ({count} chosen)")))
            .highlight_style(Self::highlight())
            .highlight_symbol("› ");
        f.render_stateful_widget(list, area, &mut self.list);
    }

    fn draw_review(&mut self, f: &mut Frame, area: Rect) {
        let mut items: Vec<ListItem> = Vec::new();
        for (i, step) in self.plan.steps.iter().enumerate() {
            items.push(ListItem::new(Text::from(vec![
                Line::from(vec![Span::styled(format!("{:>2}. ", i + 1), Style::new().dark_gray()), Span::styled(step.title.clone(), Style::new().bold())]),
                Line::styled(format!("    {}", plan::describe(&self.env, &step.action)), Style::new().dark_gray()),
            ])));
        }
        if items.is_empty() {
            items.push(ListItem::new(Line::styled("Nothing chosen.", Style::new().dark_gray())));
        }
        let title = format!("Steps ({})  ·  Enter installs", self.plan.steps.len());
        let list = List::new(items).block(Self::panel(title)).highlight_style(Style::new().bg(Color::DarkGray)).highlight_symbol("› ");
        f.render_stateful_widget(list, area, &mut self.list);
    }

    fn draw_running(&mut self, f: &mut Frame, area: Rect) {
        let total = self.plan.steps.len().max(1);
        let done = self.statuses.iter().filter(|s| matches!(s, Status::Finished(_))).count();
        let [gauge, rest] = Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).areas(area);
        let [steps, log] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(rest);

        let failed = self.failures();
        let label = if self.finished {
            if failed == 0 { "Finished".to_string() } else { format!("Finished with {failed} failed step(s)") }
        } else {
            format!("{done} of {total}")
        };
        let color = if failed > 0 { Color::Red } else if self.finished { Color::Green } else { ACCENT };
        f.render_widget(
            Gauge::default().block(Self::panel("Progress")).gauge_style(Style::new().fg(color)).ratio(done as f64 / total as f64).label(label),
            gauge,
        );

        let items: Vec<ListItem> = self
            .plan
            .steps
            .iter()
            .zip(&self.statuses)
            .map(|(step, status)| {
                let (mark, style, extra) = match status {
                    Status::Waiting => ("○", Style::new().dark_gray(), None),
                    Status::Running => ("✱", Style::new().fg(ACCENT).bold(), None),
                    Status::Finished(Outcome::Done) => ("✓", Style::new().fg(Color::Green), None),
                    Status::Finished(Outcome::Kept(why)) => ("✓", Style::new().fg(Color::Green), Some(why.clone())),
                    Status::Finished(Outcome::Skipped) => ("–", Style::new().dark_gray(), Some("skipped".into())),
                    Status::Finished(Outcome::Failed(_)) => ("✗", Style::new().fg(Color::Red).bold(), Some("failed".into())),
                };
                let mut spans = vec![Span::styled(format!("{mark} "), style), Span::styled(step.title.clone(), style)];
                if let Some(e) = extra {
                    spans.push(Span::styled(format!("  ({e})"), Style::new().dark_gray()));
                }
                ListItem::new(Line::from(spans))
            })
            .collect();
        // Keep the running step in view.
        if let Some(i) = self.statuses.iter().position(|s| matches!(s, Status::Running)) {
            self.list.select(Some(i));
        }
        let list = List::new(items).block(Self::panel("Steps"));
        f.render_stateful_widget(list, steps, &mut self.list);

        let height = log.height.saturating_sub(2) as usize;
        let start = self.log.len().saturating_sub(height);
        let lines: Vec<Line> = self.log[start..]
            .iter()
            .map(|l| {
                if l.starts_with("──") {
                    Line::styled(l.clone(), Style::new().fg(ACCENT))
                } else if l.starts_with('✗') {
                    Line::styled(l.clone(), Style::new().fg(Color::Red))
                } else {
                    Line::raw(l.clone())
                }
            })
            .collect();
        f.render_widget(Paragraph::new(lines).block(Self::panel("Output")), log);
    }

    fn draw_done(&self, f: &mut Frame, area: Rect) {
        let failed = self.failures();
        let mut lines = Vec::new();
        if failed == 0 {
            lines.push(Line::styled("Rastrum is installed.", Style::new().fg(Color::Green).bold()));
        } else {
            lines.push(Line::styled(format!("{failed} step(s) failed:"), Style::new().fg(Color::Red).bold()));
            for (step, status) in self.plan.steps.iter().zip(&self.statuses) {
                if let Status::Finished(Outcome::Failed(e)) = status {
                    lines.push(Line::from(vec![Span::styled(format!("  ✗ {}: ", step.title), Style::new().fg(Color::Red)), Span::raw(e.clone())]));
                }
            }
        }
        if !self.plan.notes.is_empty() {
            lines.push(Line::raw(""));
            lines.push(Line::styled("Left for you to do:", Style::new().bold()));
            for note in &self.plan.notes {
                lines.push(Line::raw(""));
                lines.push(Line::styled(format!("  {}", note.title), Style::new().fg(ACCENT).bold()));
                for l in &note.lines {
                    lines.push(Line::raw(format!("    {l}")));
                }
            }
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled("This list is printed again when you leave.", Style::new().dark_gray()));
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(Self::panel("Next steps")), area);
    }

    fn draw_help(&self, f: &mut Frame, area: Rect) {
        if area.height == 0 {
            return;
        }
        let text: Vec<Line> = if let Some(m) = &self.message {
            vec![Line::styled(m.clone(), Style::new().fg(Color::Yellow))]
        } else {
            match self.screen {
                Screen::Options => self.option_help(),
                Screen::Languages => vec![Line::raw(
                    "Downloads the Noto font of each language you choose into your font folder, for lyrics, titles and other text. Latin, Greek and Cyrillic scripts need nothing: Noto Serif is built in.",
                )],
                Screen::MusicFonts => match self.music_fonts.get(self.selected()) {
                    Some((m, _)) => vec![
                        Line::raw(format!("{}: {}.", m.name, m.summary)),
                        Line::raw(format!("Use it in a score with #set music(font: \"{}\"). Bravura, the default, is built in.", m.pack.family)),
                    ],
                    None => vec![],
                },
                Screen::Editors => match self.editors.get(self.selected()) {
                    Some((f, _)) => vec![Line::raw(f.id.summary())],
                    None => vec![],
                },
                Screen::Review => vec![
                    Line::raw("Nothing has changed yet. Files the installer replaces are kept with a .rastrum-backup ending;"),
                    Line::raw("existing settings you made by hand are left alone."),
                ],
                Screen::Running if self.finished => vec![Line::raw("Press Enter for what is left to do by hand.")],
                Screen::Running => vec![Line::raw("Installing… compiling can take a few minutes the first time.")],
                Screen::Done => vec![],
            }
        };
        f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }).block(Self::panel("About")), area);
    }

    fn option_help(&self) -> Vec<Line<'static>> {
        match ROWS[self.selected()] {
            Row::Build => vec![Line::raw(
                "Installs rastrum. The one program is the compiler, the language server and the live preview.",
            )],
            Row::Source => vec![Line::raw(
                "Download: the finished rastrum and desktop editor of the latest release, checked against its checksums. Nothing is compiled.",
            ), Line::raw(
                "Compile: with cargo, from the code in this checkout, with changes made since the release. Takes a few minutes the first time.",
            )],
            Row::Typst => {
                let mut lines = vec![Line::raw(
                    "Built in: everything in one binary, and the quickest live preview and watch mode: Typst keeps its work in memory between edits.",
                ), Line::raw(
                    "My Typst: a much smaller binary (about a quarter of the size) that runs the typst you already have (0.15 or later). Same output, but the preview and watch mode are slower: every edit starts typst afresh (tens of milliseconds more, more with many fonts installed).",
                )];
                if let Some(why) = self.typst.system_problem() {
                    lines.push(Line::styled(format!("My Typst is not available: {why}."), Style::new().fg(Color::Yellow)));
                }
                lines
            }
            Row::Package => vec![Line::raw(
                concat!("Links typst/rastrum into Typst's local packages so documents can #import \"@local/rastrum:", env!("CARGO_PKG_VERSION"), "\". Not needed for `rastrum compile doc.typ`."),
            )],
            Row::Plugin => vec![Line::raw(
                "Only after changing the engraver's Rust code: rebuilds typst/rastrum/rastrum.wasm (needs the wasm32-unknown-unknown target), and compiles the programs too.",
            )],
            Row::Desktop => vec![Line::raw(
                "The Rastrum desktop editor: a file explorer, your code and a live preview in one window. If you compile it, that takes a few minutes the first time, less after compiling rastrum: it uses what that compiled.",
            )],
            Row::Docs => vec![Line::raw(
                "This book, as web pages on your computer. The desktop editor opens it with Help → Documentation.",
            )],
        }
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let keys: &[(&str, &str)] = match self.screen {
            Screen::Options => &[("↑↓", "move"), ("space/←→", "change"), ("enter", "next"), ("q", "quit")],
            Screen::Languages => &[("↑↓", "move"), ("space", "choose"), ("a", "all/none"), ("d", "detected"), ("enter", "next"), ("esc", "back"), ("q", "quit")],
            Screen::MusicFonts => &[("↑↓", "move"), ("space", "choose"), ("a", "all/none"), ("enter", "next"), ("esc", "back"), ("q", "quit")],
            Screen::Editors => &[("↑↓", "move"), ("space", "choose"), ("a", "all/none"), ("d", "detected"), ("enter", "next"), ("esc", "back"), ("q", "quit")],
            Screen::Review => &[("↑↓", "scroll"), ("enter", "install"), ("esc", "back"), ("q", "quit")],
            Screen::Running if self.finished => &[("enter", "next steps"), ("q", "quit")],
            Screen::Running => &[("ctrl+c", "stop")],
            Screen::Done => &[("enter/q", "quit"), ("esc", "back to the log")],
        };
        let mut spans = Vec::new();
        for (k, v) in keys {
            spans.push(Span::styled(format!(" {k} "), Style::new().fg(Color::Black).bg(Color::Gray)));
            spans.push(Span::styled(format!(" {v}   "), Style::new().dark_gray()));
        }
        f.render_widget(Paragraph::new(Line::from(spans)), area);
    }
}

//! The application: its state, and what every message does to it. The
//! window is drawn in `view`.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::advanced::image::Handle;
use iced::advanced::widget::Id;
use iced::widget::{markdown, operation, pane_grid};
use iced::{clipboard, font, keyboard, system, theme::Mode, window, Font, Point, Size, Subscription, Task, Theme, Vector};
use rastrum_cli::session::{self, Checked, PageBox, Pages, Problem, SourceMap, View};
use rastrum_core::Severity;

use crate::buffer::{find_all, Buffer, Motion};
use crate::code::{self, Action, Mark, Metrics};
use rastrum_ide::list::{self, List};
use crate::explorer::Explorer;
use crate::highlight::Highlighter;
use crate::menu::{self, Command, Hints, Layout};
use crate::settings::{AutoSave, Settings};
use crate::theme;
use crate::worker::{self, background, Done};
use crate::{docs, native, pages, panes, relay, report, setup, wizard};

pub const EDITOR: &str = "code";
pub const FIND: &str = "find";
pub const FIELD: &str = "dialog-field";

/// An open file.
pub struct Doc {
    pub id: u64,
    /// For a new score, where it would be: nothing is there yet.
    pub path: PathBuf,
    pub untitled: bool,
    pub buffer: Buffer,
    pub highlighter: Highlighter,
    pub scroll: Vector,
    /// The placeholders of a template or completion Tab still visits.
    stops: Vec<Range<usize>>,
    /// The file changed on disk while there were changes here.
    pub conflict: bool,
    /// The text of the file on disk when it was last read or written here.
    disk: String,
    /// When the text last changed, and whether a timer to save it runs.
    edited: Instant,
    timed: bool,
}

impl Doc {
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }
}

/// How large a preview's pages are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    Fit,
    By(f32),
}

pub struct Image {
    pub id: u128,
    pub scale: f32,
    pub handle: Handle,
}

/// One preview pane.
pub struct Preview {
    pub id: u64,
    pub view: View,
    pub zoom: Zoom,
    /// The last pages that compiled.
    pub pages: Option<Pages>,
    pub map: Option<Arc<SourceMap>>,
    pub error: Option<String>,
    /// For a score without music: what to write.
    pub no_music: Option<String>,
    pub millis: f64,
    pub images: Vec<Option<Image>>,
    /// Pages being drawn: page, content and scale.
    drawing: Vec<(usize, u128, u32)>,
    pub size: Size,
    pub offset: Vector,
    pub highlight: Option<PageBox>,
    /// When this program last scrolled it.
    scrolled: Option<Instant>,
}

impl Preview {
    fn new(id: u64, view: View) -> Preview {
        Preview {
            id,
            view,
            zoom: Zoom::Fit,
            pages: None,
            map: None,
            error: None,
            no_music: None,
            millis: 0.0,
            images: vec![],
            drawing: vec![],
            size: Size::ZERO,
            offset: Vector::ZERO,
            highlight: None,
            scrolled: None,
        }
    }

    pub fn scroll_id(&self) -> Id {
        Id::from(format!("preview-{}", self.id))
    }

    /// Pixels to a point.
    pub fn scale(&self) -> f32 {
        match self.zoom {
            Zoom::By(z) => z * 96.0 / 72.0,
            Zoom::Fit => {
                let widest = self.pages.iter().flat_map(|p| (0..p.len()).map(|i| p.size(i).0 as f32)).fold(0.0, f32::max);
                // One long system would be too small to read; a short one
                // needs no blowing up.
                ((self.size.width - 2.0 * pages::GAP - 12.0) / widest.max(1.0)).clamp(0.2, 3.0)
            }
        }
    }

    pub fn places(&self) -> Vec<iced::Rectangle> {
        let scale = self.scale();
        let sizes: Vec<Size> = self.pages.iter().flat_map(|p| (0..p.len()).map(|i| p.size(i))).map(|(w, h)| Size::new(w as f32 * scale, h as f32 * scale)).collect();
        pages::place(&sizes, self.width())
    }

    pub fn width(&self) -> f32 {
        (self.size.width - 12.0).max(0.0)
    }
}

/// Where the mouse is in the window: x and y, as bits.
static MOUSE: AtomicU64 = AtomicU64::new(0);

fn mouse() -> Point {
    let at = MOUSE.load(Ordering::Relaxed);
    Point::new(f32::from_bits((at >> 32) as u32), f32::from_bits(at as u32))
}

/// A short menu where the mouse was pressed.
#[derive(Clone, Debug, PartialEq)]
pub enum PopUp {
    /// Of a file or folder in the explorer.
    Row(PathBuf),
    /// The formats to export a view to.
    Export(View),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Explorer,
    Code,
    Preview(u64),
}

/// What to do once the user has decided about unsaved changes.
#[derive(Clone, Debug, PartialEq)]
pub enum After {
    Close(Vec<u64>),
    Quit,
}

pub enum Dialog {
    Unsaved(After),
    Templates,
    Preferences,
    About,
    Line(String),
    /// A new file or folder, or with a path to rename, another name for it.
    Name { folder: PathBuf, make_folder: bool, rename: Option<PathBuf>, name: String, error: Option<String> },
    SetUp(Box<setup::SetUp>),
    Report(Box<report::Report>),
    Wizard(Box<wizard::Wizard>),
}

#[derive(Default)]
pub struct Finder {
    pub open: bool,
    pub needle: String,
    pub with: String,
    pub found: Vec<Range<usize>>,
}

pub struct Hover {
    pub at: Point,
    pub text: markdown::Content,
}

#[derive(Clone, Debug)]
pub enum Message {
    Run(Command),
    Native(Command),
    MenuOpen(Option<usize>),
    MenuEnter(usize),
    Code(Action),
    Key(keyboard::Event),
    Compiled(Done),
    Drawn { preview: u64, page: usize, id: u128, scale: f32, night: bool, image: Result<Handle, String> },
    // The explorer.
    Row(PathBuf, bool),
    PopUp(PopUp),
    ClosePopUp,
    NewIn(PathBuf, bool),
    Rename(PathBuf),
    FilesChanged(BTreeSet<PathBuf>),
    // Tabs.
    Tab(u64),
    CloseTab(u64),
    /// For a file that changed on disk: read it again, or keep what is here.
    Reload(u64, bool),
    // Previews.
    PreviewSized(u64, Size),
    PreviewScrolled(u64, Vector),
    Click(u64, usize, f64, f64),
    Show(u64, View),
    ZoomTo(u64, Zoom),
    ZoomBy(u64, f32),
    ClosePreview(u64),
    Resize(pane_grid::ResizeEvent),
    // Finding.
    Needle(String),
    With(String),
    FindNext,
    ReplaceOne,
    ReplaceAll,
    CloseFind,
    // Completion.
    Accept(usize),
    // Problems.
    Jump(PathBuf, Range<usize>),
    Fix(PathBuf, Range<usize>, String),
    // Dialogs.
    CloseDialog,
    Field(String),
    Submit,
    SaveThen(bool),
    Template(&'static str),
    Accent(theme::Accent),
    /// The accent colour as it is typed.
    AccentText(String),
    /// `every`, `line` or `off`.
    BarNumbers(&'static str),
    BarPrefix(String),
    CodeFont(String),
    CodeSize(f32),
    AutoSave(AutoSave),
    /// The milliseconds nothing is typed for before a file is saved.
    AutoSaveDelay(u64),
    SetUp(setup::Message),
    /// The time to save this file may have come.
    SaveDue(u64),
    Report(report::Message),
    Wizard(wizard::Message),
    /// Write the files of the new score wizard.
    CreateScore,
    // Files.
    Picked(Option<PathBuf>),
    /// The system asked for these files or folders.
    Opened(Vec<PathBuf>),
    Folder(PathBuf),
    PickedFolder(Option<PathBuf>),
    SavedAs(u64, Option<PathBuf>, Option<After>),
    /// Export this view.
    Export(View, &'static str),
    ExportTo(PathBuf, View, &'static str, Option<PathBuf>),
    /// What was exported, and the files or what went wrong.
    Exported(String, Result<Vec<PathBuf>, String>),
    /// A file of another music program to read as a new score.
    Import(PathBuf),
    /// The file that was imported, and its source or what went wrong.
    Imported(PathBuf, Result<session::Imported, String>),
    Pasted(Option<String>),
    OpenLink(String),
    // The window and the system.
    Window(window::Id, WindowEvent),
    Handle(isize),
    Mode(Mode),
}

#[derive(Clone, Debug)]
pub enum WindowEvent {
    Opened(Size),
    Resized(Size),
    Rescaled(f32),
    Unfocused,
    Close,
    Dropped(PathBuf),
}

pub struct App {
    pub settings: Settings,
    saved_settings: Settings,
    pub system: Mode,
    /// Whether the pages' images are dark ones.
    drawn_night: bool,
    pub metrics: Metrics,
    /// What is typed for the accent colour in the preferences.
    pub accent: String,
    pub fonts: Vec<String>,
    window: Option<window::Id>,
    factor: f32,
    pub docs: Vec<Doc>,
    pub active: Option<u64>,
    next: u64,
    pub explorer: Explorer,
    pub grid: pane_grid::State<Slot>,
    pub previews: Vec<Preview>,
    /// The size of the code's text area.
    code: Size,
    pub menu: Option<usize>,
    pub popped: Option<(PopUp, Point)>,
    pub dialog: Option<Dialog>,
    /// A report that was closed before it was sent.
    draft: Option<Box<report::Report>>,
    /// The last export, as `Message::Exported` told it.
    exported: Option<(String, Result<Vec<PathBuf>, String>)>,
    pub find: Finder,
    pub list: Option<List>,
    pub hover: Option<Hover>,
    pub marks: Vec<Mark>,
    pub hints: code::Hints,
    pub problems: Vec<Problem>,
    pub checked: Option<Arc<Checked>>,
    /// The file `checked` was found from.
    checked_from: Option<PathBuf>,
    pub parts: Vec<String>,
    /// The layouts that the project's `rastrum.toml` defines.
    pub layouts: Vec<String>,
    /// The last thing that happened, and whether it went wrong.
    pub status: Option<(String, bool)>,
    pub busy: usize,
    compile: std::sync::mpsc::Sender<worker::Request>,
    watcher: Option<notify::RecommendedWatcher>,
    watched: BTreeSet<PathBuf>,
}

/// Menu items with a check mark.
pub fn is_check(c: Command) -> bool {
    matches!(c, Command::AutoSave | Command::Explorer | Command::Problems | Command::Layout(_) | Command::StackPreviews | Command::FollowCursor | Command::SyncScroll | Command::DarkPages | Command::Hints(_) | Command::Theme(_))
}

impl App {
    /// Start with these files or this folder, or the last session.
    pub fn new(args: &[PathBuf]) -> (App, Task<Message>) {
        session::init();
        let settings = Settings::load();
        let (compile, done) = worker::start();
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut fonts: Vec<String> = db.faces().filter(|f| f.monospaced).filter_map(|f| Some(f.families.first()?.0.clone())).collect();
        fonts.push(crate::settings::CODE_FONT.into());
        fonts.sort();
        fonts.dedup();
        let mut app = App {
            system: Mode::None,
            drawn_night: false,
            metrics: Metrics::new(Font::MONOSPACE, settings.code_size),
            accent: settings.accent.to_string(),
            fonts,
            window: None,
            factor: 1.0,
            docs: vec![],
            active: None,
            next: 1,
            explorer: Explorer::default(),
            grid: pane_grid::State::new(Slot::Code).0,
            previews: vec![],
            code: Size::new(600.0, 600.0),
            menu: None,
            popped: None,
            dialog: None,
            draft: None,
            exported: None,
            find: Finder::default(),
            list: None,
            hover: None,
            marks: vec![],
            hints: code::Hints::default(),
            problems: vec![],
            checked: None,
            checked_from: None,
            parts: vec![],
            layouts: vec![],
            status: None,
            busy: 0,
            compile,
            watcher: None,
            watched: BTreeSet::new(),
            saved_settings: settings.clone(),
            settings,
        };
        app.measure();
        let views = [View::Score, View::File];
        for i in 0..app.settings.previews {
            let view = views[i % 2].clone();
            app.add_preview(view);
        }
        app.arrange();

        let mut tasks = vec![Task::run(done, Message::Compiled), system::theme().map(Message::Mode)];
        if let Some(rx) = native::events() {
            tasks.push(Task::run(rx, Message::Native));
        }
        if let Some(rx) = native::opened() {
            tasks.push(Task::run(rx, Message::Opened));
        }
        let (tx, changes) = iced::futures::channel::mpsc::unbounded();
        app.watcher = watch(tx);
        tasks.push(Task::run(changes, Message::FilesChanged));

        let args: Vec<PathBuf> = args.iter().map(|a| std::path::absolute(a).unwrap_or_else(|_| a.clone())).collect();
        if args.is_empty() {
            let folder = app.settings.folder.clone().filter(|f| f.is_dir());
            app.set_folder(folder);
            let (open, active) = (app.settings.open.clone(), app.settings.active);
            for f in &open {
                let _ = app.read_file(f);
            }
            app.active = app.docs.get(active).or(app.docs.last()).map(|d| d.id);
        } else {
            for a in &args {
                if a.is_dir() {
                    app.set_folder(Some(a.clone()));
                } else {
                    if app.explorer.root.is_none() {
                        app.set_folder(project_folder(a));
                    }
                    match app.read_file(a) {
                        Ok(id) => app.active = Some(id),
                        Err(e) => app.status = Some((e, true)),
                    }
                }
            }
        }
        if !app.settings.set_up && setup::available() {
            app.dialog = Some(Dialog::SetUp(Box::new(setup::SetUp::new())));
            app.settings.set_up = true;
        } else if let Some(crash) = report::last_run() {
            tasks.push(app.report(Box::new(report::Report::of_crash(crash))));
        }
        tasks.push(app.switched());
        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        match self.doc() {
            Some(d) => format!("{}{} — Rastrum", if d.buffer.is_dirty() { "• " } else { "" }, d.name()),
            None => "Rastrum".into(),
        }
    }

    /// Whether the previews' pages are dark.
    pub fn night(&self) -> bool {
        self.settings.dark_pages && self.dark()
    }

    pub fn dark(&self) -> bool {
        self.settings.theme.is_dark(self.system)
    }

    pub fn theme(&self) -> Theme {
        theme::theme(self.dark(), self.settings.accent)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen_with(|event, status, window| match event {
            iced::Event::Keyboard(k @ keyboard::Event::KeyPressed { .. }) if status == iced::event::Status::Ignored => Some(Message::Key(k)),
            iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: p }) => {
                // Kept aside: a message for each move would draw the window again.
                MOUSE.store((p.x.to_bits() as u64) << 32 | p.y.to_bits() as u64, Ordering::Relaxed);
                None
            }
            iced::Event::Window(e) => Some(Message::Window(
                window,
                match e {
                    window::Event::Opened { size, .. } => WindowEvent::Opened(size),
                    window::Event::Resized(s) => WindowEvent::Resized(s),
                    window::Event::Rescaled(f) => WindowEvent::Rescaled(f),
                    window::Event::Unfocused => WindowEvent::Unfocused,
                    window::Event::CloseRequested => WindowEvent::Close,
                    window::Event::FileDropped(p) => WindowEvent::Dropped(p),
                    _ => return None,
                },
            )),
            _ => None,
        });
        Subscription::batch([events, system::theme_changes().map(Message::Mode)])
    }

    // ── What is open ────────────────────────────────────────────────────

    pub fn doc(&self) -> Option<&Doc> {
        self.docs.iter().find(|d| Some(d.id) == self.active)
    }

    fn doc_mut(&mut self) -> Option<&mut Doc> {
        self.docs.iter_mut().find(|d| Some(d.id) == self.active)
    }

    /// The size of the code's text area.
    pub fn code_size(&self) -> Size {
        self.code
    }

    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn open_text(&mut self, path: PathBuf, untitled: bool, text: &str) -> u64 {
        let id = self.id();
        let buffer = Buffer::new(text);
        session::set_text(&path, Some(buffer.text().to_string()));
        let highlighter = Highlighter::new(buffer.line_count(), !session::is_score(&path));
        let disk = buffer.text().to_string();
        self.docs.push(Doc { id, path, untitled, buffer, highlighter, scroll: Vector::ZERO, stops: vec![], conflict: false, disk, edited: Instant::now(), timed: false });
        id
    }

    /// Open a file, or find it among those open.
    fn read_file(&mut self, path: &Path) -> Result<u64, String> {
        // One name for each file, so that it opens once.
        let path = canonical(path);
        if let Some(d) = self.docs.iter().find(|d| d.path == path) {
            return Ok(d.id);
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        let text = String::from_utf8(bytes).ok().filter(|t| !t.contains('\0')).ok_or_else(|| format!("{} is not a text file", path.display()))?;
        Ok(self.open_text(path, false, &text))
    }

    fn open(&mut self, path: &Path) -> Task<Message> {
        match self.read_file(path) {
            Ok(id) => {
                self.active = Some(id);
                Task::batch([self.switched(), focus()])
            }
            Err(e) => {
                self.status = Some((e, true));
                Task::none()
            }
        }
    }

    fn new_score(&mut self, snippet: &str) -> Task<Message> {
        let folder = self.explorer.root.clone().or_else(dirs::document_dir).or_else(dirs::home_dir).unwrap_or_default();
        let path = (1..).map(|n| folder.join(if n == 1 { "Untitled.ras".to_string() } else { format!("Untitled {n}.ras") })).find(|p| !p.exists() && !self.docs.iter().any(|d| d.path == *p)).expect("a free name");
        let id = self.open_text(path, true, "");
        self.active = Some(id);
        self.dialog = None;
        let mut tasks = vec![];
        if !snippet.is_empty() {
            tasks.push(self.insert_snippet(snippet, 0..0));
        }
        tasks.push(self.switched());
        tasks.push(focus());
        Task::batch(tasks)
    }

    /// The score that is open, if nothing is written in it.
    pub fn blank(&self) -> Option<&Doc> {
        self.doc().filter(|d| session::is_score(&d.path) && d.buffer.text().trim().is_empty())
    }

    /// Write what the new score wizard has, and open it.
    fn create_score(&mut self) -> Task<Message> {
        let Some(Dialog::Wizard(w)) = &mut self.dialog else { return Task::none() };
        if let Some(step) = w.unfinished(wizard::Step::Files) {
            w.step = step;
            return Task::none();
        }
        let files = w.files();
        let one = w.shape() == rastrum_ide::project::Files::One;
        let made = w.target().and_then(|target| {
            if one {
                // A blank file is there to be written in; no other is replaced.
                let open = self.docs.iter().find(|d| !d.untitled && d.path == canonical(&target));
                let taken = match open {
                    Some(d) => !d.buffer.text().trim().is_empty(),
                    None => target.exists() && !std::fs::read_to_string(&target).is_ok_and(|t| t.trim().is_empty()),
                };
                if taken {
                    return Err(format!("{} already exists", target.display()));
                }
                let folder = target.parent().unwrap_or(Path::new(""));
                std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&target, &files[0].1)).map_err(|e| format!("Cannot write {}: {e}", target.display()))?;
                return Ok((target.clone(), folder.to_path_buf()));
            }
            session::create_project(&target, &files).map_err(|e| {
                let mut c = e.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
            })?;
            Ok((target.join(&files[0].0), target))
        });
        let (main, folder) = match made {
            Ok(m) => m,
            Err(e) => {
                w.problem = Some(e);
                return Task::none();
            }
        };
        self.dialog = None;
        // That the last file was empty says nothing about this one.
        self.checked = None;
        self.previews.iter_mut().for_each(|p| p.no_music = None);
        // An empty new score made way for this one.
        if let Some(id) = self.blank().filter(|d| d.untitled).map(|d| d.id) {
            let _ = self.discard(After::Close(vec![id]));
        }
        if !one || self.explorer.root.is_none() {
            // Several files are no use unseen.
            self.settings.explorer |= !one;
            self.set_folder(if one { project_folder(&main) } else { Some(folder.clone()) });
            self.arrange();
        }
        self.settings.projects = if one { self.settings.projects.take() } else { folder.parent().map(Path::to_path_buf) };
        self.explorer.refresh();
        // One that is open already gets the text as an edit.
        if let Some(d) = self.docs.iter_mut().find(|d| d.path == canonical(&main)) {
            let all = 0..d.buffer.text().len();
            d.buffer.replace(all, &files[0].1);
            d.buffer.place(0, false);
            d.buffer.mark_saved();
            d.disk = d.buffer.text().to_string();
            d.conflict = false;
            session::set_text(&d.path, Some(d.disk.clone()));
        }
        let open = self.open(&main);
        let made = if one { main.display().to_string() } else { format!("{} with {} files", folder.display(), files.len()) };
        self.status = Some((format!("Created {made}"), false));
        Task::batch([open, self.edited()])
    }

    /// Show an imported score in a new tab, unsaved, named after its file.
    /// What the file has that the score does not goes in comments at its top.
    fn imported(&mut self, from: &Path, source: &str, notes: &[String]) -> Task<Message> {
        if self.explorer.root.is_none() {
            self.set_folder(project_folder(from));
        }
        let stem = from.file_stem().unwrap_or_default().to_string_lossy();
        let path = (1..).map(|n| from.with_file_name(if n == 1 { format!("{stem}.ras") } else { format!("{stem} {n}.ras") })).find(|p| !p.exists() && !self.docs.iter().any(|d| d.path == *p)).expect("a free name");
        let name = from.file_name().unwrap_or_default().to_string_lossy();
        let mut text = String::new();
        if !notes.is_empty() {
            text.push_str(&format!("// Imported from {name}. Not as in the file:\n"));
            notes.iter().for_each(|n| text.push_str(&format!("// - {}\n", n.replace('\n', " "))));
            text.push('\n');
        }
        text.push_str(source);
        let status = format!("Imported {name}");
        let id = self.open_text(path, true, "");
        self.active = Some(id);
        self.dialog = None;
        // Typed in, so that it counts as unsaved.
        if let Some(d) = self.docs.iter_mut().find(|d| d.id == id) {
            d.buffer.replace(0..0, &text);
            d.buffer.place(0, false);
        }
        let tasks = [self.edited(), self.switched(), focus()];
        self.status = Some((status, false));
        Task::batch(tasks)
    }

    fn set_folder(&mut self, folder: Option<PathBuf>) {
        let folder = folder.map(|f| canonical(&f));
        if let Some(f) = &folder {
            self.settings.remember(f);
        }
        self.settings.folder = folder.clone();
        self.explorer.set_root(folder);
        self.watch();
    }

    /// Another file is shown.
    fn switched(&mut self) -> Task<Message> {
        self.list = None;
        self.hover = None;
        self.menu = None;
        self.left_code(self.active);
        if let Some(path) = self.doc().map(|d| d.path.clone()) {
            self.explorer.reveal(&path);
        }
        self.search();
        self.colour();
        self.mark();
        self.watch();
        self.compile();
        Task::batch([self.follow_cursor(), self.keep_settings()])
    }

    // ── Compiling ───────────────────────────────────────────────────────

    fn compile(&mut self) {
        let Some(doc) = self.doc() else { return };
        let typst = doc.path.extension().is_some_and(|e| e == "typ");
        if !typst && !session::is_score(&doc.path) {
            // A rastrum.toml, say: the previews stay as they are.
            return;
        }
        let mut views: Vec<View> = vec![];
        for p in &self.previews {
            if !views.contains(&p.view) {
                views.push(p.view.clone());
            }
        }
        let _ = self.compile.send(worker::Request { path: doc.path.clone(), views });
    }

    fn compiled(&mut self, done: Done) -> Task<Message> {
        let current = |app: &App, path: &Path| app.doc().is_some_and(|d| d.path == path);
        match done {
            Done::Fetching(what) => {
                self.status = (!what.is_empty()).then_some((what, false));
                Task::none()
            }
            Done::Checked(path, checked) if current(self, &path) => {
                self.checked = checked;
                self.checked_from = Some(path.clone());
                self.list_problems();
                self.mark();
                if !self.problems.iter().any(|p| p.severity == Severity::Error) {
                    self.parts = self.checked.as_ref().map(|c| c.parts()).unwrap_or_default();
                    self.layouts = session::layouts(&path);
                    // Another project does not have the last one's parts.
                    let mut again = false;
                    for p in &mut self.previews {
                        if matches!(&p.view, View::Part(l) if !self.parts.contains(l)) || matches!(&p.view, View::Layout(l) if !self.layouts.contains(l)) {
                            p.view = View::Score;
                            again = true;
                        }
                    }
                    if again {
                        self.compile();
                    }
                }
                Task::none()
            }
            Done::Compiled(path, view, c) if current(self, &path) => {
                let no_music = c.no_music().map(str::to_string);
                for p in self.previews.iter_mut().filter(|p| p.view == view) {
                    p.millis = c.millis;
                    match &c.pages {
                        Ok(new) => {
                            p.pages = Some(new.clone());
                            p.images.resize_with(new.len(), || None);
                            p.map = c.map.clone();
                            p.error = None;
                            p.no_music = no_music.clone();
                        }
                        Err(e) => p.error = Some(e.trim().to_string()),
                    }
                }
                Task::batch([self.draw_pages(), self.follow_cursor()])
            }
            _ => Task::none(),
        }
    }

    /// Draw the pages in sight that are out of date, off the main thread.
    /// What was drawn before stays until the new image is there.
    fn draw_pages(&mut self) -> Task<Message> {
        let factor = self.factor;
        let night = self.night();
        if night != self.drawn_night {
            self.drawn_night = night;
            for p in &mut self.previews {
                p.images.iter_mut().for_each(|i| *i = None);
                p.drawing.clear();
            }
        }
        let mut tasks = vec![];
        for p in &mut self.previews {
            let Some(doc) = p.pages.clone() else { continue };
            let places = p.places();
            let (top, bottom) = (p.offset.y - p.size.height, p.offset.y + 2.0 * p.size.height);
            let wanted = p.scale() * factor;
            for (i, r) in places.iter().enumerate() {
                if r.y + r.height < top - 2.0 * p.size.height || r.y > bottom + 2.0 * p.size.height {
                    // Far away: its image is not worth its memory.
                    p.images[i] = None;
                    continue;
                }
                if r.y + r.height < top || r.y > bottom {
                    continue;
                }
                let (w, h) = doc.size(i);
                // At most 40 million pixels (160 MB) and 16384 to a side.
                let most = (40e6 / (w * h)).sqrt().min(16384.0 / w.max(h)) as f32;
                let scale = wanted.min(most);
                let id = doc.id(i);
                if p.images[i].as_ref().is_some_and(|m| m.id == id && m.scale == scale) || p.drawing.contains(&(i, id, scale.to_bits())) {
                    continue;
                }
                p.drawing.push((i, id, scale.to_bits()));
                let (doc, preview) = (doc.clone(), p.id);
                tasks.push(background(
                    move || {
                        let mut r = doc.render(i, scale as f64);
                        if night {
                            pages::darken(&mut r.rgba);
                        }
                        Handle::from_rgba(r.width, r.height, r.rgba)
                    },
                    move |image| Message::Drawn { preview, page: i, id, scale, night, image },
                ));
            }
        }
        Task::batch(tasks)
    }

    // ── The code ────────────────────────────────────────────────────────

    fn measure(&mut self) {
        let family = &self.settings.code_font;
        // iced keeps font names for good; there are few.
        let font = Font { family: font::Family::Name(leak(family)), ..Font::MONOSPACE };
        self.metrics = Metrics::new(font, self.settings.code_size);
    }

    /// What was found wrong, the worst first.
    fn list_problems(&mut self) {
        self.problems = self.checked.as_ref().map(|c| c.problems()).unwrap_or_default();
        if self.blank().is_some() {
            // The preview offers to set an empty score up; that it is empty
            // needs no warning.
            self.problems.retain(|p| p.code != "W0023");
        }
        self.problems.sort_by_key(|p| p.severity as u8);
    }

    /// Colour the lines in sight.
    fn colour(&mut self) {
        let (h, line) = (self.code.height, self.metrics.line);
        if let Some(d) = self.doc_mut() {
            for t in d.buffer.take_touched() {
                d.highlighter.touch(&t);
            }
            let last = ((d.scroll.y + h) / line) as usize + 2;
            let buffer = &d.buffer;
            d.highlighter.read(last, |i| buffer.line(i));
        }
    }

    /// The problems of the file shown, underlined, and its hints.
    fn mark(&mut self) {
        self.marks = match self.doc() {
            Some(d) => self.problems.iter().filter(|p| canonical(&p.path) == canonical(&d.path)).map(|p| Mark { range: p.range.clone(), severity: p.severity }).collect(),
            None => vec![],
        };
        self.hints = match (self.doc(), &self.checked) {
            (Some(d), Some(c)) => {
                let text = d.buffer.text();
                code::Hints::new(rastrum_ide::inlay_hints(text, &c.events_in(&d.path), &self.settings.inlay_hints, 0..text.len()))
            }
            _ => code::Hints::default(),
        };
    }

    /// The text changed: tell everyone.
    fn edited(&mut self) -> Task<Message> {
        self.hover = None;
        let Some(d) = self.doc_mut() else { return Task::none() };
        session::set_text(&d.path, Some(d.buffer.text().to_string()));
        self.list_problems();
        self.colour();
        self.mark();
        self.search();
        self.compile();
        self.reveal_cursor();
        let due = self.active.map_or_else(Task::none, |id| self.save_later(id));
        Task::batch([self.follow_cursor(), due])
    }

    /// Scroll the code so that the cursor is in sight.
    fn reveal_cursor(&mut self) {
        let (m, size) = (self.metrics, self.code);
        let pushed = self.doc().map_or(0.0, |d| self.hints.push(&d.buffer.line_range(d.buffer.line_of(d.buffer.cursor())), d.buffer.cursor(), &m));
        let Some(d) = self.doc_mut() else { return };
        let (line, column) = d.buffer.line_column(d.buffer.cursor());
        let y = line as f32 * m.line;
        // Two lines of context, when there is room for them.
        let margin = (2.0 * m.line).min(size.height / 4.0);
        if y - margin < d.scroll.y {
            d.scroll.y = (y - margin).max(0.0);
        } else if y + m.line + margin > d.scroll.y + size.height {
            d.scroll.y = y + m.line + margin - size.height;
        }
        let x = column as f32 * m.digit + pushed;
        let side = 6.0 * m.digit;
        if x < d.scroll.x + side {
            d.scroll.x = (x - side).max(0.0);
        } else if x + side > d.scroll.x + size.width {
            d.scroll.x = x + side - size.width;
        }
        self.colour();
    }

    fn scroll_to(&mut self, to: Vector) {
        let (m, size) = (self.metrics, self.code);
        let hints = std::mem::take(&mut self.hints);
        if let Some(d) = self.doc_mut() {
            let width = |r: Range<usize>| r.len() as f32 * m.digit + hints.push(&r, usize::MAX, &m);
            let widest = (0..d.buffer.line_count()).map(|l| width(d.buffer.line_range(l))).fold(0.0, f32::max) + 4.0 * m.digit;
            let high = code::content_height(d.buffer.line_count(), m.line, size.height);
            d.scroll = Vector::new(to.x.clamp(0.0, (widest - size.width).max(0.0)), to.y.clamp(0.0, (high - size.height).max(0.0)));
        }
        self.hints = hints;
        self.colour();
        self.hover = None;
    }

    /// Show what is written at the cursor in every preview.
    fn follow_cursor(&mut self) -> Task<Message> {
        let Some((path, at)) = self.doc().map(|d| (d.path.clone(), d.buffer.cursor())) else { return Task::none() };
        let follow = self.settings.follow_cursor;
        let mut tasks = vec![];
        for p in &mut self.previews {
            let found = p.map.as_ref().filter(|_| follow).and_then(|m| m.find(&path, at));
            if p.highlight == found {
                continue;
            }
            p.highlight = found;
            let Some(b) = found.and_then(|b| pages::box_on(&p.places(), &b)) else { continue };
            let size = Size::new(p.size.width - 12.0, p.size.height - 12.0);
            let aim = |at: f32, long: f32, offset: f32, view: f32| if at < offset + 20.0 || at + long > offset + view - 20.0 { (at + long / 2.0 - view / 2.0).max(0.0) } else { offset };
            let to = Vector::new(aim(b.x, b.width, p.offset.x, size.width), aim(b.y, b.height, p.offset.y, size.height));
            if to != p.offset {
                p.scrolled = Some(Instant::now());
                tasks.push(operation::scroll_to(p.scroll_id(), operation::AbsoluteOffset { x: Some(to.x), y: Some(to.y) }));
            }
        }
        Task::batch(tasks)
    }

    fn act(&mut self, action: Action) -> Task<Message> {
        let page = (self.code.height / self.metrics.line).max(3.0) as usize - 2;
        let list_open = self.list.is_some();
        if let Action::Resized(size) = action {
            self.code = size;
            self.colour();
            return Task::none();
        }
        if matches!(action, Action::Focused) {
            self.menu = None;
            self.popped = None;
            return Task::none();
        }
        if matches!(action, Action::Blurred) {
            self.left_code(None);
            return Task::none();
        }
        let typed = match &action {
            Action::Type(t) => Some(t.clone()),
            _ => None,
        };
        let Some(d) = self.doc_mut() else { return Task::none() };
        let b = &mut d.buffer;
        // How far the text after the cursor moves, for the placeholders.
        let (length, start) = (b.text().len(), b.selection().start);
        match action {
            Action::Type(t) => b.insert(&t),
            Action::Newline => b.newline(),
            Action::Backspace { word } => b.backspace(word),
            Action::Delete { word } => b.delete(word),
            Action::Tab if !d.stops.is_empty() => {
                let next = d.stops.remove(0);
                b.select(next);
                self.reveal_cursor();
                return self.follow_cursor();
            }
            Action::Tab => b.indent(),
            Action::BackTab => b.outdent(),
            Action::Go(m, select) => {
                let m = match m {
                    Motion::Up(0) => Motion::Up(page),
                    Motion::Down(0) => Motion::Down(page),
                    m => m,
                };
                b.go(m, select);
                return self.moved();
            }
            Action::Place(at, select) => {
                b.place(at, select);
                return self.moved();
            }
            Action::Select(r) => {
                b.select(r);
                return self.moved();
            }
            Action::Follow(at) => {
                b.place(at, false);
                return Task::batch([self.moved(), self.definition()]);
            }
            Action::Scroll(by) => {
                let to = d.scroll + by;
                self.list = None;
                self.scroll_to(to);
                return Task::none();
            }
            Action::ScrollTo(y) => {
                let to = Vector::new(d.scroll.x, y);
                self.list = None;
                self.scroll_to(to);
                return Task::none();
            }
            Action::Hover(at) => {
                self.hover = at.and_then(|(offset, point)| self.explain(offset, point));
                return Task::none();
            }
            Action::Escape => {
                if self.list.take().is_none() && self.hover.take().is_none() {
                    if let Some(d) = self.doc_mut() {
                        if d.stops.is_empty() {
                            self.find.open = false;
                            self.search();
                        } else {
                            d.stops.clear();
                        }
                    }
                }
                return Task::none();
            }
            Action::ListUp | Action::ListDown => {
                if let Some(l) = &mut self.list {
                    let n = l.items.len();
                    l.chosen = if matches!(action, Action::ListUp) { (l.chosen + n - 1) % n } else { (l.chosen + 1) % n };
                    return operation::scroll_to("completions", operation::AbsoluteOffset { x: None, y: Some((l.chosen as f32 - 4.0).max(0.0) * crate::view::LIST_ROW) });
                }
                return Task::none();
            }
            Action::ListAccept => {
                let chosen = self.list.as_ref().map_or(0, |l| l.chosen);
                return self.accept(chosen);
            }
            Action::Resized(_) | Action::Focused | Action::Blurred => return Task::none(),
        }
        let grown = d.buffer.text().len() as isize - length as isize;
        for s in d.stops.iter_mut().filter(|s| s.start >= start) {
            *s = s.start.saturating_add_signed(grown)..s.end.saturating_add_signed(grown);
        }
        let task = self.edited();
        self.suggest(typed.as_deref(), list_open);
        task
    }

    /// The cursor moved without a change to the text.
    fn moved(&mut self) -> Task<Message> {
        self.list = None;
        self.hover = None;
        self.reveal_cursor();
        self.follow_cursor()
    }

    /// Open or update the list of completions after typing.
    fn suggest(&mut self, typed: Option<&str>, was_open: bool) {
        self.list = None;
        let Some(d) = self.doc().filter(|d| session::is_score(&d.path)) else { return };
        let (text, at) = (d.buffer.text(), d.buffer.cursor());
        self.list = list::suggest(text, at, typed, was_open, &self.parts);
    }

    fn accept(&mut self, i: usize) -> Task<Message> {
        let Some(item) = self.list.take().and_then(|l| l.items.into_iter().nth(i)) else { return Task::none() };
        if item.snippet {
            self.insert_snippet(&item.insert, item.replace)
        } else {
            if let Some(d) = self.doc_mut() {
                d.buffer.replace(item.replace, &item.insert);
            }
            self.edited()
        }
    }

    fn insert_snippet(&mut self, snippet: &str, range: Range<usize>) -> Task<Message> {
        let (text, stops) = list::expand(snippet);
        if let Some(d) = self.doc_mut() {
            let at = range.start;
            d.buffer.replace(range, &text);
            d.stops = stops.into_iter().map(|r| at + r.start..at + r.end).collect();
            if !d.stops.is_empty() {
                let first = d.stops.remove(0);
                d.buffer.select(first);
            }
        }
        self.edited()
    }

    /// What the mouse rests on: its problems, and its documentation.
    fn explain(&self, offset: usize, at: Point) -> Option<Hover> {
        let d = self.doc()?;
        let mut parts: Vec<String> = vec![];
        for p in self.problems.iter().filter(|p| canonical(&p.path) == canonical(&d.path) && p.range.start <= offset && offset <= p.range.end) {
            let kind = match p.severity {
                Severity::Error => "Error",
                Severity::Warning => "Warning",
                Severity::Info => "Note",
            };
            parts.push(format!("**{kind}** {}", p.message));
            parts.extend(p.notes.iter().cloned());
        }
        if session::is_score(&d.path) {
            let events = self.checked.as_ref().map(|c| c.events_in(&d.path)).unwrap_or_default();
            if let Some((text, _)) = rastrum_ide::hover(d.buffer.text(), offset, &events) {
                parts.push(text);
            }
        }
        (!parts.is_empty()).then(|| Hover { at, text: markdown::Content::parse(&parts.join("\n\n")) })
    }

    /// The note at the cursor in words, for the status bar.
    pub fn place(&self) -> Option<String> {
        let d = self.doc()?;
        let at = d.buffer.cursor();
        let events = self.checked.as_ref()?.events_in(&d.path);
        let e = events.iter().find(|e| e.start <= at && at <= e.end)?;
        Some(format!("{}, bar {}, beat {}", e.part, e.bar, e.beat))
    }

    fn definition(&mut self) -> Task<Message> {
        let Some(d) = self.doc() else { return Task::none() };
        let at = d.buffer.cursor();
        let (paths, texts) = session::project_files(&d.path);
        if let Some((_, file)) = rastrum_ide::nav::includes(d.buffer.text()).into_iter().find(|(r, _)| r.start <= at && at <= r.end) {
            let target = d.path.parent().unwrap_or(Path::new("")).join(file);
            return self.open(&target);
        }
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        match rastrum_ide::nav::definition(&refs, 0, at) {
            Some(l) => self.jump(&paths[l.file].clone(), l.range),
            None => {
                self.status = Some(("Nothing here is defined elsewhere in the project".into(), false));
                Task::none()
            }
        }
    }

    /// Show a place in a file, selected.
    fn jump(&mut self, path: &Path, range: Range<usize>) -> Task<Message> {
        let known = self.docs.iter().find(|d| canonical(&d.path) == canonical(path)).map(|d| d.id);
        let id = match known.map_or_else(|| self.read_file(path), Ok) {
            Ok(id) => id,
            Err(e) => {
                self.status = Some((e, true));
                return Task::none();
            }
        };
        let mut tasks = vec![];
        if self.active != Some(id) {
            self.active = Some(id);
            tasks.push(self.switched());
        }
        if !self.settings.code {
            self.settings.code = true;
            self.arrange();
        }
        if let Some(d) = self.doc_mut() {
            d.buffer.select(range);
        }
        tasks.push(self.moved());
        tasks.push(focus());
        Task::batch(tasks)
    }

    fn next_problem(&mut self, back: bool) -> Task<Message> {
        let Some(d) = self.doc() else { return Task::none() };
        let here = d.buffer.selection().start;
        let mut at: Vec<Range<usize>> = self.marks.iter().map(|m| m.range.clone()).collect();
        at.sort_by_key(|r| r.start);
        let next = if back { at.iter().rev().find(|r| r.start < here).or(at.last()) } else { at.iter().find(|r| r.start > here).or(at.first()) };
        match (next.cloned(), self.problems.first()) {
            (Some(r), _) => self.jump(&d.path.clone(), r),
            (None, Some(p)) => self.jump(&p.path.clone(), p.range.clone()),
            (None, None) => {
                self.status = Some(("No problems".into(), false));
                Task::none()
            }
        }
    }

    // ── Finding ─────────────────────────────────────────────────────────

    fn search(&mut self) {
        self.find.found = match self.doc() {
            Some(d) if self.find.open => find_all(d.buffer.text(), &self.find.needle),
            _ => vec![],
        };
    }

    fn find_next(&mut self, back: bool) -> Task<Message> {
        if !self.find.open {
            if self.find.needle.is_empty() {
                return self.run(Command::Find);
            }
            self.find.open = true;
            self.search();
        }
        let Some(d) = self.doc() else { return Task::none() };
        let here = d.buffer.selection();
        let all = &self.find.found;
        let next = if back { all.iter().rev().find(|r| r.start < here.start).or(all.last()) } else { all.iter().find(|r| r.start >= here.end).or(all.first()) };
        if let Some(r) = next.cloned() {
            if let Some(d) = self.doc_mut() {
                d.buffer.select(r);
            }
            return self.moved();
        }
        Task::none()
    }

    // ── Panes ───────────────────────────────────────────────────────────

    fn add_preview(&mut self, view: View) {
        let id = self.id();
        self.previews.push(Preview::new(id, view));
    }

    fn shape(&self) -> panes::Shape {
        panes::Shape { explorer: self.settings.explorer, code: self.settings.code, stacked: self.settings.stacked }
    }

    /// Lay the panes out as the settings say.
    fn arrange(&mut self) {
        let slots: Vec<Slot> = self.previews.iter().map(|p| Slot::Preview(p.id)).collect();
        self.grid = pane_grid::State::with_configuration(panes::arrange(&self.shape(), &slots, &self.settings.ratios));
    }

    /// Keep the share a divider was dragged to.
    fn resized(&mut self, e: pane_grid::ResizeEvent) {
        self.grid.resize(e.split, e.ratio);
        panes::keep(&self.shape(), self.grid.layout(), e.split, e.ratio, &mut self.settings.ratios);
    }

    fn lay_out(&mut self, layout: Layout) -> Task<Message> {
        let (code, n) = match layout {
            Layout::Code => (true, 0),
            Layout::Previews(n) => (true, n),
            Layout::PreviewOnly => (false, self.previews.len().max(1)),
        };
        self.settings.code = code;
        if n != self.previews.len() {
            // The widths were for another number of panes.
            self.settings.ratios.truncate(1);
        }
        self.previews.truncate(n);
        while self.previews.len() < n {
            let view = self.another_view();
            self.add_preview(view);
        }
        self.settings.previews = n;
        self.arrange();
        self.compile();
        if code { focus() } else { Task::none() }
    }

    /// Something the previews do not show yet.
    fn another_view(&self) -> View {
        let shown = |v: &View| self.previews.iter().any(|p| p.view == *v);
        let parts = self.parts.iter().filter(|_| self.parts.len() > 1).map(|p| View::Part(p.clone()));
        std::iter::once(View::Score).chain(parts).find(|v| !shown(v)).unwrap_or(View::File)
    }

    pub fn layout(&self) -> Option<Layout> {
        match (self.settings.code, self.previews.len()) {
            (true, 0) => Some(Layout::Code),
            (true, n) => Some(Layout::Previews(n)),
            (false, _) => Some(Layout::PreviewOnly),
        }
    }

    // ── Files ───────────────────────────────────────────────────────────

    /// Save a file once nothing was typed for a while, if that is wanted.
    fn save_later(&mut self, id: u64) -> Task<Message> {
        let (mode, delay) = (self.settings.auto_save, self.delay());
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else { return Task::none() };
        d.edited = Instant::now();
        // One timer a file: it looks again if there was typing meanwhile.
        if mode != AutoSave::AfterDelay || d.timed || d.untitled {
            return Task::none();
        }
        d.timed = true;
        wait(id, delay)
    }

    fn delay(&self) -> Duration {
        Duration::from_millis(self.settings.auto_save_delay.clamp(100, 60_000))
    }

    fn save_due(&mut self, id: u64) -> Task<Message> {
        let (mode, delay) = (self.settings.auto_save, self.delay());
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else { return Task::none() };
        d.timed = false;
        if mode != AutoSave::AfterDelay {
            return Task::none();
        }
        let left = delay.saturating_sub(d.edited.elapsed());
        if !left.is_zero() {
            d.timed = true;
            return wait(id, left);
        }
        self.auto_save(&[id]);
        Task::none()
    }

    /// The code lost the focus, or shows this other file now.
    fn left_code(&mut self, now: Option<u64>) {
        if self.settings.auto_save == AutoSave::OnFocusChange {
            let ids: Vec<u64> = self.docs.iter().map(|d| d.id).filter(|id| Some(*id) != now).collect();
            self.auto_save(&ids);
        }
    }

    /// Save those of these files that can be without a question: not a new
    /// score, nor over what another program has done to a file.
    fn auto_save(&mut self, ids: &[u64]) {
        if self.settings.auto_save == AutoSave::Off {
            return;
        }
        let mut again = false;
        for id in ids {
            let Some(d) = self.docs.iter_mut().find(|d| d.id == *id && d.buffer.is_dirty() && !d.untitled && !d.conflict) else { continue };
            match std::fs::read(&d.path) {
                Ok(b) => {
                    let now = Buffer::new(&String::from_utf8_lossy(&b));
                    if now.text() != d.disk && now.text() != d.buffer.text() {
                        d.conflict = true;
                        continue;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    self.status = Some((format!("{} is not on the disk any more: save it to bring it back", d.name()), true));
                    continue;
                }
                // Writing says what is wrong.
                Err(_) => {}
            }
            // The previews have a score's text already, but not a rastrum.toml's.
            let score = session::is_score(&d.path);
            again |= self.write(*id, true) && !score;
        }
        if again {
            self.compile();
        }
    }

    /// Write a file. One that is saved by itself is only told about if that
    /// fails.
    fn write(&mut self, id: u64, by_itself: bool) -> bool {
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else { return false };
        // To another name first, so that a full disk does not cost the file.
        let tmp = d.path.with_file_name(format!(".{}.rastrum-save", d.name()));
        let keep = std::fs::metadata(&d.path).map(|m| m.permissions());
        let done = std::fs::write(&tmp, d.buffer.to_disk())
            .and_then(|()| if let Ok(p) = keep { std::fs::set_permissions(&tmp, p) } else { Ok(()) })
            .and_then(|()| std::fs::rename(&tmp, std::fs::canonicalize(&d.path).unwrap_or(d.path.clone())))
            // A folder without room for a second file may still take this.
            .or_else(|_| {
                let _ = std::fs::remove_file(&tmp);
                std::fs::write(&d.path, d.buffer.to_disk())
            });
        match done {
            Ok(()) => {
                d.buffer.mark_saved();
                d.untitled = false;
                d.conflict = false;
                d.disk = d.buffer.text().to_string();
                if !by_itself {
                    self.status = Some((format!("Saved {}", d.name()), false));
                    self.explorer.refresh();
                } else if self.status.as_ref().is_some_and(|(s, _)| s.starts_with("Cannot save")) {
                    self.status = None;
                }
                true
            }
            Err(e) => {
                self.status = Some((format!("Cannot save {}: {e}", d.path.display()), true));
                false
            }
        }
    }

    fn save(&mut self, id: u64, ask: bool, then: Option<After>) -> Task<Message> {
        let Some(d) = self.docs.iter().find(|d| d.id == id) else { return Task::none() };
        if d.untitled || ask {
            let dialog = rfd::AsyncFileDialog::new().set_title("Save As").set_file_name(d.name()).set_directory(d.path.parent().unwrap_or(Path::new("."))).add_filter("Rastrum scores", &["ras"]).add_filter("All files", &["*"]);
            return Task::perform(async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) }, move |p| Message::SavedAs(id, p, then.clone()));
        }
        if self.write(id, false) {
            // Files that are not open here may include this one.
            self.compile();
            return then.map_or_else(Task::none, |t| self.go_on(t));
        }
        Task::none()
    }

    fn saved_as(&mut self, id: u64, path: PathBuf, then: Option<After>) -> Task<Message> {
        let path = if path.extension().is_none() { path.with_extension("ras") } else { path };
        let path = path.parent().map(|p| canonical(p).join(path.file_name().unwrap_or_default())).unwrap_or(path);
        if self.docs.iter().any(|d| d.id != id && d.path == path) {
            self.status = Some((format!("{} is open in another tab", path.display()), true));
            return Task::none();
        }
        if let Some(d) = self.docs.iter_mut().find(|d| d.id == id) {
            session::set_text(&d.path, None);
            d.path = path.clone();
            session::set_text(&path, Some(d.buffer.text().to_string()));
            d.highlighter = Highlighter::new(d.buffer.line_count(), !session::is_score(&path));
        }
        if self.write(id, false) {
            // Written now, the file has one name for good.
            if let Some(d) = self.docs.iter_mut().find(|d| d.id == id) {
                d.path = canonical(&d.path);
            }
            if self.explorer.root.is_none() {
                self.set_folder(project_folder(&path));
            }
            let task = self.switched();
            return Task::batch([task, then.map_or_else(Task::none, |t| self.go_on(t))]);
        }
        Task::none()
    }

    fn unsaved(&self, after: &After) -> Vec<u64> {
        let of = |d: &&Doc| match after {
            After::Close(ids) => ids.contains(&d.id),
            After::Quit => true,
        };
        // A new score nothing was written in is not worth a question.
        self.docs.iter().filter(of).filter(|d| d.buffer.is_dirty() && !(d.untitled && d.buffer.text().trim().is_empty())).map(|d| d.id).collect()
    }

    pub fn unsaved_names(&self, after: &After) -> Vec<String> {
        let ids = self.unsaved(after);
        self.docs.iter().filter(|d| ids.contains(&d.id)).map(Doc::name).collect()
    }

    /// Close or quit, asking first about what is not saved.
    fn go_on(&mut self, after: After) -> Task<Message> {
        self.auto_save(&self.unsaved(&after));
        if !self.unsaved(&after).is_empty() {
            return self.show(Dialog::Unsaved(after));
        }
        self.dialog = None;
        self.discard(after)
    }

    fn discard(&mut self, after: After) -> Task<Message> {
        match after {
            After::Close(ids) => {
                for id in ids {
                    let Some(i) = self.docs.iter().position(|d| d.id == id) else { continue };
                    let d = self.docs.remove(i);
                    session::set_text(&d.path, None);
                    if self.active == Some(id) {
                        self.active = self.docs.get(i.min(self.docs.len().saturating_sub(1))).map(|d| d.id);
                    }
                }
                if self.active.is_none() {
                    self.problems.clear();
                    self.checked = None;
                    for p in &mut self.previews {
                        *p = Preview { zoom: p.zoom, size: p.size, ..Preview::new(p.id, p.view.clone()) };
                    }
                }
                self.switched()
            }
            After::Quit => {
                let _ = self.keep_settings();
                iced::exit()
            }
        }
    }

    /// Files or folders changed on disk.
    fn files_changed(&mut self, paths: BTreeSet<PathBuf>) -> Task<Message> {
        self.explorer.refresh();
        let mut again = false;
        for d in self.docs.iter_mut().filter(|d| !d.untitled) {
            if !paths.contains(&d.path) {
                continue;
            }
            // Gone, or being replaced: another change follows.
            let Ok(text) = std::fs::read_to_string(&d.path) else { continue };
            let new = Buffer::new(&text);
            // Saved here, perhaps with more typed since: no news.
            if new.text() == d.disk {
                d.conflict = false;
                continue;
            }
            if new.text() == d.buffer.text() {
                d.disk = new.text().to_string();
                d.conflict = false;
                continue;
            }
            if d.buffer.is_dirty() {
                d.conflict = true;
                continue;
            }
            // As an edit, so that it can be undone.
            let at = d.buffer.cursor();
            let all = 0..d.buffer.text().len();
            d.buffer.replace(all, new.text());
            d.buffer.place(at, false);
            d.buffer.mark_saved();
            d.disk = new.text().to_string();
            session::set_text(&d.path, Some(d.buffer.text().to_string()));
            again = true;
        }
        // A file of the project that is not open, or its rastrum.toml.
        again |= paths.iter().any(|p| (session::is_score(p) || p.file_name().is_some_and(|n| n == "rastrum.toml")) && !self.docs.iter().any(|d| d.path == *p));
        self.watch();
        if again {
            self.colour();
            self.search();
            self.compile();
        }
        Task::none()
    }

    /// Watch the folders that show and those of the open files.
    fn watch(&mut self) {
        use notify::{RecursiveMode, Watcher};
        let mut want = self.explorer.folders();
        want.extend(self.docs.iter().filter(|d| !d.untitled).filter_map(|d| d.path.parent().map(Path::to_path_buf)));
        let Some(w) = &mut self.watcher else { return };
        for gone in self.watched.difference(&want) {
            let _ = w.unwatch(gone);
        }
        for new in want.difference(&self.watched) {
            let _ = w.watch(new, RecursiveMode::NonRecursive);
        }
        self.watched = want;
    }

    fn export(&mut self, view: View, format: &'static str) -> Task<Message> {
        let Some(d) = self.doc() else { return Task::none() };
        let path = d.path.clone();
        let to = session::export_path(&path, &view, format);
        let dialog = rfd::AsyncFileDialog::new().set_title(format!("Export {}", format.to_uppercase())).set_directory(to.parent().filter(|p| p.is_dir()).or(path.parent()).unwrap_or(Path::new("."))).set_file_name(to.file_name().unwrap_or_default().to_string_lossy()).add_filter(format.to_uppercase(), &[format]);
        Task::perform(async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) }, move |out| Message::ExportTo(path.clone(), view.clone(), format, out))
    }

    fn keep_settings(&mut self) -> Task<Message> {
        self.settings.open = self.docs.iter().filter(|d| !d.untitled).map(|d| d.path.clone()).collect();
        self.settings.active = self.docs.iter().filter(|d| !d.untitled).position(|d| Some(d.id) == self.active).unwrap_or(0);
        if self.settings != self.saved_settings {
            self.settings.save();
            self.saved_settings = self.settings.clone();
        }
        Task::none()
    }

    // ── Commands ────────────────────────────────────────────────────────

    /// Whether a command can run now, and whether its menu item is checked.
    pub fn state(&self, c: Command) -> (bool, Option<bool>) {
        use Command as C;
        let doc = self.doc();
        let score = doc.is_some_and(|d| session::is_score(&d.path) || d.path.extension().is_some_and(|e| e == "typ"));
        let enabled = match c {
            C::Save | C::SaveAs | C::CloseTab | C::Find | C::FindNext | C::FindPrevious | C::GoToLine | C::Paste | C::SelectAll | C::ToggleComment | C::Complete | C::Definition => doc.is_some(),
            C::SaveAll => self.docs.iter().any(|d| d.buffer.is_dirty()),
            C::Export(f) => score && (matches!(f, "pdf" | "svg" | "png") || doc.is_some_and(|d| session::is_score(&d.path))),
            C::ExportParts => doc.is_some_and(|d| session::is_score(&d.path) && !d.untitled),
            C::Undo => doc.is_some_and(|d| d.buffer.can_undo()),
            C::Redo => doc.is_some_and(|d| d.buffer.can_redo()),
            C::Cut | C::Copy => doc.is_some_and(|d| !d.buffer.selection().is_empty()),
            C::NextProblem | C::PreviousProblem => !self.problems.is_empty(),
            C::QuickFix => self.problems.iter().any(|p| !p.fixes.is_empty()),
            C::NextTab | C::PreviousTab => self.docs.len() > 1,
            C::ZoomIn | C::ZoomOut | C::ZoomFit | C::StackPreviews => !self.previews.is_empty(),
            C::SetUp => setup::available(),
            _ => true,
        };
        let checked = is_check(c).then(|| match c {
            C::Explorer => self.settings.explorer,
            C::Problems => self.settings.problems,
            C::Layout(l) => self.layout() == Some(l),
            C::AutoSave => self.settings.auto_save != AutoSave::Off,
            C::StackPreviews => self.settings.stacked,
            C::FollowCursor => self.settings.follow_cursor,
            C::SyncScroll => self.settings.sync_scroll,
            C::DarkPages => self.settings.dark_pages,
            C::Hints(Hints::BarNumbers) => self.settings.inlay_hints.bar_numbers != "off",
            C::Hints(Hints::Pitches) => self.settings.inlay_hints.pitches,
            C::Hints(Hints::Durations) => self.settings.inlay_hints.durations,
            C::Theme(t) => self.settings.theme == t,
            _ => false,
        });
        (enabled, checked)
    }

    fn run(&mut self, c: Command) -> Task<Message> {
        use Command as C;
        self.menu = None;
        self.popped = None;
        if !self.state(c).0 {
            return Task::none();
        }
        match c {
            C::New => {
                let projects = self.settings.projects.clone().filter(|p| p.is_dir()).or_else(dirs::document_dir).or_else(dirs::home_dir).unwrap_or_default();
                // A new score that was never saved has no name to keep.
                let blank = self.blank().filter(|d| !d.untitled).map(|d| d.path.clone());
                let w = wizard::Wizard::new(self.explorer.root.clone(), projects, blank.as_deref());
                let show = self.show(Dialog::Wizard(Box::new(w)));
                Task::batch([show, wizard::focus(wizard::TEXT).map(Message::Wizard)])
            }
            C::NewEmpty => self.new_score(""),
            C::NewFromTemplate => self.show(Dialog::Templates),
            C::OpenFile => {
                let mut dialog = rfd::AsyncFileDialog::new().set_title("Open File").add_filter("Scores", &["ras", "typ", "toml"]).add_filter("All files", &["*"]);
                if let Some(dir) = self.doc().and_then(|d| d.path.parent()).or(self.explorer.root.as_deref()) {
                    dialog = dialog.set_directory(dir);
                }
                Task::perform(async move { dialog.pick_file().await.map(|f| f.path().to_path_buf()) }, Message::Picked)
            }
            C::Import => {
                let mut dialog = rfd::AsyncFileDialog::new().set_title("Import").add_filter("Music files", session::IMPORTS).add_filter("All files", &["*"]);
                if let Some(dir) = self.doc().and_then(|d| d.path.parent()).or(self.explorer.root.as_deref()) {
                    dialog = dialog.set_directory(dir);
                }
                Task::perform(async move { dialog.pick_file().await.map(|f| f.path().to_path_buf()) }, |p| p.map_or(Message::Picked(None), Message::Import))
            }
            C::OpenFolder => {
                let mut dialog = rfd::AsyncFileDialog::new().set_title("Open Folder");
                if let Some(dir) = &self.explorer.root {
                    dialog = dialog.set_directory(dir);
                }
                Task::perform(async move { dialog.pick_folder().await.map(|f| f.path().to_path_buf()) }, Message::PickedFolder)
            }
            C::Save | C::SaveAs => self.active.map_or_else(Task::none, |id| self.save(id, c == C::SaveAs, None)),
            C::SaveAll => {
                let dirty: Vec<u64> = self.docs.iter().filter(|d| d.buffer.is_dirty() && !d.untitled).map(|d| d.id).collect();
                for id in dirty {
                    self.write(id, false);
                }
                self.compile();
                match self.docs.iter().find(|d| d.untitled && d.buffer.is_dirty()).map(|d| d.id) {
                    Some(id) => self.save(id, true, None),
                    None => Task::none(),
                }
            }
            C::AutoSave => {
                let on = self.settings.auto_save != AutoSave::Off;
                self.receive(Message::AutoSave(if on { AutoSave::Off } else { AutoSave::AfterDelay }))
            }
            // What the first preview shows, or else the whole score.
            C::Export(f) => self.export(self.previews.first().map_or(View::Score, |p| p.view.clone()), f),
            C::ExportParts => {
                let Some(path) = self.doc().map(|d| d.path.clone()) else { return Task::none() };
                self.busy += 1;
                self.status = Some(("Exporting the full score and every part…".into(), false));
                background(move || session::export_parts(&path).map(|p| vec![p]), |r| Message::Exported("The full score and parts".into(), r.and_then(|r| r)))
            }
            C::CloseTab => self.active.map_or_else(Task::none, |id| self.go_on(After::Close(vec![id]))),
            C::Preferences => {
                self.accent = self.settings.accent.to_string();
                self.show(Dialog::Preferences)
            }
            C::Quit => self.go_on(After::Quit),
            C::Undo | C::Redo => {
                if let Some(d) = self.doc_mut() {
                    d.stops.clear();
                    if c == C::Undo { d.buffer.undo() } else { d.buffer.redo() }
                }
                self.list = None;
                self.edited()
            }
            C::Cut | C::Copy => {
                let Some(d) = self.doc_mut() else { return Task::none() };
                let text = d.buffer.selected().to_string();
                let copy = clipboard::write(text);
                if c == C::Copy {
                    return copy;
                }
                Task::batch([copy, self.act(Action::Delete { word: false })])
            }
            C::Paste => clipboard::read().map(Message::Pasted),
            C::SelectAll => {
                if let Some(d) = self.doc_mut() {
                    d.buffer.select(0..d.buffer.text().len());
                }
                Task::none()
            }
            C::Find => {
                if let Some(s) = self.doc().map(|d| d.buffer.selected()).filter(|s| !s.is_empty() && !s.contains('\n')) {
                    self.find.needle = s.to_string();
                }
                self.find.open = true;
                self.search();
                Task::batch([operation::focus(FIND), operation::select_all(FIND)])
            }
            C::FindNext => self.find_next(false),
            C::FindPrevious => self.find_next(true),
            C::ToggleComment => {
                if let Some(d) = self.doc_mut() {
                    d.buffer.toggle_comment();
                }
                self.edited()
            }
            C::Complete => {
                self.list = self.doc().and_then(|d| list::list(d.buffer.text(), d.buffer.cursor(), &self.parts));
                Task::none()
            }
            C::QuickFix => {
                let Some(d) = self.doc() else { return Task::none() };
                let at = d.buffer.cursor();
                let here = |p: &&Problem| canonical(&p.path) == canonical(&d.path) && !p.fixes.is_empty();
                let fix = self.problems.iter().filter(here).find(|p| p.range.start <= at && at <= p.range.end).map(|p| (p.path.clone(), p.fixes[0].clone()));
                match fix {
                    Some((path, f)) => self.fix(&path, f.range, &f.replacement),
                    None => {
                        self.status = Some(("Put the cursor on an underlined problem to fix it".into(), false));
                        Task::none()
                    }
                }
            }
            C::Explorer => {
                self.settings.explorer = !self.settings.explorer;
                self.arrange();
                self.keep_settings()
            }
            C::Problems => {
                self.settings.problems = !self.settings.problems;
                self.keep_settings()
            }
            C::Layout(l) => {
                let t = self.lay_out(l);
                Task::batch([t, self.keep_settings()])
            }
            C::AddPreview => {
                let view = self.another_view();
                self.add_preview(view);
                self.settings.previews = self.previews.len();
                self.settings.ratios.truncate(1);
                self.arrange();
                self.compile();
                self.keep_settings()
            }
            C::StackPreviews => {
                self.settings.stacked = !self.settings.stacked;
                self.settings.ratios.truncate(1);
                self.arrange();
                self.keep_settings()
            }
            C::ZoomIn | C::ZoomOut | C::ZoomFit => {
                let ids: Vec<u64> = self.previews.iter().map(|p| p.id).collect();
                Task::batch(ids.into_iter().map(|id| {
                    self.update(match c {
                        C::ZoomIn => Message::ZoomBy(id, 1.2),
                        C::ZoomOut => Message::ZoomBy(id, 1.0 / 1.2),
                        _ => Message::ZoomTo(id, Zoom::Fit),
                    })
                }))
            }
            C::TextLarger => self.update(Message::CodeSize(self.settings.code_size + 1.0)),
            C::TextSmaller => self.update(Message::CodeSize(self.settings.code_size - 1.0)),
            C::FollowCursor => {
                self.settings.follow_cursor = !self.settings.follow_cursor;
                Task::batch([self.follow_cursor(), self.keep_settings()])
            }
            C::DarkPages => {
                self.settings.dark_pages = !self.settings.dark_pages;
                Task::batch([self.draw_pages(), self.keep_settings()])
            }
            C::Hints(which) => {
                let h = &mut self.settings.inlay_hints;
                match which {
                    Hints::BarNumbers => h.bar_numbers = if h.bar_numbers == "off" { "every" } else { "off" }.into(),
                    Hints::Pitches => h.pitches = !h.pitches,
                    Hints::Durations => h.durations = !h.durations,
                }
                self.mark();
                self.keep_settings()
            }
            C::SyncScroll => {
                self.settings.sync_scroll = !self.settings.sync_scroll;
                self.keep_settings()
            }
            C::Theme(t) => {
                self.settings.theme = t;
                Task::batch([self.draw_pages(), self.keep_settings()])
            }
            C::GoToLine => self.show(Dialog::Line(String::new())),
            C::Definition => self.definition(),
            C::NextProblem => self.next_problem(false),
            C::PreviousProblem => self.next_problem(true),
            C::NextTab | C::PreviousTab => {
                let n = self.docs.len();
                if let Some(i) = self.docs.iter().position(|d| Some(d.id) == self.active) {
                    self.active = Some(self.docs[if c == C::NextTab { (i + 1) % n } else { (i + n - 1) % n }].id);
                }
                Task::batch([self.switched(), focus()])
            }
            C::Documentation => {
                self.status = docs::open().err().map(|e| (e, true));
                Task::none()
            }
            C::Website => self.update(Message::OpenLink(docs::WEBSITE.into())),
            C::ReportBug => {
                let report = self.draft.take().unwrap_or_else(|| Box::new(report::Report::new()));
                self.report(report)
            }
            C::SetUp => self.show(Dialog::SetUp(Box::new(setup::SetUp::new()))),
            C::About => self.show(Dialog::About),
        }
    }

    fn show(&mut self, d: Dialog) -> Task<Message> {
        self.dialog = Some(d);
        self.hover = None;
        self.left_code(None);
        Task::batch([operation::focus(FIELD), operation::select_all(FIELD)])
    }

    // ── Reporting a bug ─────────────────────────────────────────────────

    fn report(&mut self, mut report: Box<report::Report>) -> Task<Message> {
        report.refresh(self.facts());
        let system = system::information().map(|i| Message::Report(report::Message::System(Box::new(i))));
        let capture = self.capture();
        Task::batch([self.show(Dialog::Report(report)), system, capture])
    }

    /// The pages in sight and what was exported, for a report.
    fn capture(&self) -> Task<Message> {
        let mut pages = vec![];
        for p in &self.previews {
            let Some(doc) = p.pages.clone().filter(|d| !d.is_empty()) else { continue };
            // The page in the middle of the pane, or the nearest to it.
            let middle = p.offset.y + p.size.height / 2.0;
            let far = |r: &iced::Rectangle| (r.y - middle).max(middle - r.y - r.height).max(0.0);
            let page = p.places().iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map_or(0, |(i, _)| i);
            let old = if p.error.is_some() { ", before the error" } else { "" };
            let caption = format!("Preview of {}, page {} of {}{old}", view_name(&p.view), page + 1, doc.len());
            if pages.len() < 3 && !pages.iter().any(|(_, _, c)| *c == caption) {
                pages.push((doc, page, caption));
            }
        }
        let written = self.exported.as_ref().and_then(|(_, r)| r.clone().ok()).unwrap_or_default();
        let make = move || {
            let mut files = report::exported(&written);
            let mut room = report::FILES - files.iter().map(|f| f.data.len()).sum::<usize>();
            for (doc, page, caption) in pages {
                let (w, h) = doc.size(page);
                // Twice the size of print on a screen, or as large as a long page may be.
                let scale = 2.0_f64.min((8e6 / (w * h)).sqrt()).min(8000.0 / w.max(h));
                let r = doc.render(page, scale);
                let Ok(data) = report::png(r.width, r.height, &r.rgba) else { continue };
                if data.len() > room {
                    continue;
                }
                room -= data.len();
                let n = files.iter().filter(|f| f.part == report::Part::Preview).count() + 1;
                files.push(report::Attachment { part: report::Part::Preview, name: format!("preview-{n}.png"), caption, data: Arc::new(data), picture: Some(Handle::from_rgba(r.width, r.height, r.rgba)) });
            }
            files
        };
        background(make, |files| Message::Report(report::Message::Captured(files.unwrap_or_default())))
    }

    /// What may help to understand a bug.
    fn facts(&self) -> report::Facts {
        let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let (w, h) = self.settings.window;
        let window = format!("Window {w:.0} × {h:.0} at {:.0}%, {} theme, previews: {}", self.factor * 100.0, if self.dark() { "dark" } else { "light" }, self.previews.len());
        let mut messages: Vec<String> = self.problems.iter().take(20).map(|p| format!("{:?} {} ({}:{}:{}): {}", p.severity, p.code, name(&p.path), p.line, p.column, p.message)).collect();
        for e in self.previews.iter().filter_map(|p| p.error.clone()).chain(self.status.iter().filter(|(_, wrong)| *wrong).map(|(s, _)| s.clone())) {
            if !messages.contains(&e) {
                messages.push(e);
            }
        }
        let score = self.doc().filter(|d| !d.buffer.text().trim().is_empty()).map(|d| (d.name(), d.buffer.text().to_string()));
        let folders = self.explorer.root.iter().cloned().chain(self.docs.iter().filter_map(|d| d.path.parent().map(Path::to_path_buf))).collect();
        let export = self.exported.as_ref().map(|(what, r)| (what.clone(), r.as_ref().err().map(|e| if e.is_empty() { "The score has errors.".into() } else { e.clone() })));
        report::Facts { window, messages: messages.join("\n"), export, score, folders }
    }

    fn reporting(&mut self, m: report::Message) -> Task<Message> {
        use report::Message as M;
        let Some(Dialog::Report(r)) = &mut self.dialog else { return Task::none() };
        let browse = |r: &mut report::Report, url: &str| match open::that_detached(url) {
            Ok(()) => true,
            Err(e) => {
                r.problem = Some(format!("Cannot open the browser: {e}. Copy the report, and file it at {}/issues.", docs::WEBSITE));
                false
            }
        };
        match m {
            M::Send if r.ready() => {
                let Some(to) = r.relay.clone() else { return Task::none() };
                r.sending = true;
                r.problem = None;
                let parcel = r.parcel();
                return background(move || relay::send(&to, &parcel), |a| Message::Report(M::Sent(a.and_then(|a| a))));
            }
            M::Look => {
                if let report::Stage::Filed(url) = &r.stage {
                    let url = url.clone();
                    browse(r, &url);
                }
            }
            M::Form if r.ready() => {
                let link = r.link();
                if browse(r, &link.url) {
                    let copy = if link.paste { clipboard::write(r.plain()) } else { Task::none() };
                    r.stage = report::Stage::Form(link);
                    // Beside the browser, to drag them into the form.
                    match r.put_down() {
                        Ok(Some(folder)) => {
                            let _ = open::that_detached(folder);
                        }
                        Ok(None) => {}
                        Err(e) => r.problem = Some(format!("Cannot write the files to add: {e}")),
                    }
                    return copy;
                }
            }
            M::Send | M::Form => {}
            M::Similar => {
                let url = r.similar();
                browse(r, &url);
            }
            M::Copy => {
                r.copied = true;
                return clipboard::write(r.plain());
            }
            M::Finish => {
                r.finish();
                self.dialog = None;
                return focus();
            }
            m => r.update(m),
        }
        Task::none()
    }

    fn fix(&mut self, path: &Path, range: Range<usize>, with: &str) -> Task<Message> {
        let jump = self.jump(path, range.clone());
        if let Some(d) = self.doc_mut().filter(|d| canonical(&d.path) == canonical(path)) {
            d.buffer.replace(range, with);
        }
        Task::batch([jump, self.edited()])
    }

    // ── Messages ────────────────────────────────────────────────────────

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.receive(message);
        native::sync(self.dark(), |c| self.state(c));
        task
    }

    fn preview(&mut self, id: u64) -> Option<&mut Preview> {
        self.previews.iter_mut().find(|p| p.id == id)
    }

    fn receive(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Run(c) => self.run(c),
            // The menu bar works while a dialog is open; only leaving does here.
            Message::Native(c) if self.dialog.is_some() && c != Command::Quit => Task::none(),
            Message::Native(c) => self.run(c),
            Message::MenuOpen(m) => {
                self.menu = if self.menu == m { None } else { m };
                Task::none()
            }
            Message::MenuEnter(i) => {
                if self.menu.is_some() {
                    self.menu = Some(i);
                }
                Task::none()
            }
            Message::Code(a) => self.act(a),
            Message::Key(k) => self.key(k),
            Message::Compiled(d) => self.compiled(d),
            Message::Drawn { night, .. } if night != self.drawn_night => Task::none(),
            Message::Drawn { preview, page, id, scale, image, .. } => {
                let Some(p) = self.preview(preview) else { return Task::none() };
                p.drawing.retain(|d| *d != (page, id, scale.to_bits()));
                let current = p.pages.as_ref().is_some_and(|d| page < d.len() && d.id(page) == id);
                match image {
                    Ok(handle) if current => p.images[page] = Some(Image { id, scale, handle }),
                    Ok(_) => {}
                    Err(e) => p.error = Some(e),
                }
                Task::none()
            }

            Message::Row(path, folder) => {
                self.popped = None;
                if folder {
                    self.explorer.toggle(&path);
                    self.watch();
                    return Task::none();
                }
                let text = ["pdf", "svg", "png", "jpg", "jpeg", "mxl", "mid", "midi", "wav", "mp3", "otf", "ttf", "zip"];
                if path.extension().is_some_and(|e| text.contains(&e.to_string_lossy().to_lowercase().as_str())) {
                    if let Err(e) = open::that_detached(&path) {
                        self.status = Some((format!("Cannot open {}: {e}", path.display()), true));
                    }
                    return Task::none();
                }
                self.open(&path)
            }
            Message::ClosePopUp => {
                self.popped = None;
                Task::none()
            }
            Message::PopUp(what) => {
                self.popped = Some((what, mouse()));
                Task::none()
            }
            Message::NewIn(folder, make_folder) => {
                self.popped = None;
                self.show(Dialog::Name { folder, make_folder, rename: None, name: if make_folder { String::new() } else { "score.ras".into() }, error: None })
            }
            Message::Rename(path) => {
                self.popped = None;
                let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                self.show(Dialog::Name { folder: path.parent().unwrap_or(Path::new("")).to_path_buf(), make_folder: false, rename: Some(path), name, error: None })
            }
            Message::FilesChanged(paths) => self.files_changed(paths),

            Message::Tab(id) => {
                self.active = Some(id);
                Task::batch([self.switched(), focus()])
            }
            Message::CloseTab(id) => self.go_on(After::Close(vec![id])),

            Message::Reload(id, reload) => {
                let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else { return Task::none() };
                d.conflict = false;
                let disk = std::fs::read_to_string(&d.path);
                if let Ok(text) = &disk {
                    d.disk = Buffer::new(text).text().to_string();
                }
                if reload {
                    match disk {
                        Ok(text) => {
                            let all = 0..d.buffer.text().len();
                            d.buffer.replace(all, Buffer::new(&text).text());
                            d.buffer.place(0, false);
                            d.buffer.mark_saved();
                        }
                        Err(e) => self.status = Some((format!("Cannot read {}: {e}", d.path.display()), true)),
                    }
                }
                self.edited()
            }

            Message::PreviewSized(id, size) => {
                if let Some(p) = self.preview(id) {
                    p.size = size;
                }
                self.draw_pages()
            }
            Message::PreviewScrolled(id, offset) => {
                let sync = self.settings.sync_scroll;
                let Some(p) = self.preview(id) else { return Task::none() };
                p.offset = offset;
                let own = p.scrolled.is_some_and(|t| t.elapsed().as_millis() < 400);
                // The code goes to the system a third of the way down.
                let y = offset.y + p.size.height / 3.0;
                let system = p.places().iter().position(|r| r.y <= y && y <= r.y + r.height).and_then(|i| {
                    let r = p.places()[i];
                    p.map.as_ref()?.system_start(i, ((y - r.y) / r.height) as f64)
                });
                let line = self.metrics.line;
                if let Some(j) = system.filter(|_| sync && !own) {
                    let to = self.doc().filter(|d| canonical(&d.path) == canonical(&j.path)).map(|d| Vector::new(0.0, d.buffer.line_of(j.start.min(d.buffer.text().len())) as f32 * line - 3.0 * line));
                    if let Some(to) = to {
                        self.scroll_to(to);
                    }
                }
                self.draw_pages()
            }
            Message::Click(id, page, x, y) => {
                self.menu = None;
                let Some(jump) = self.preview(id).and_then(|p| p.map.as_ref()?.at(page, x, y)) else { return Task::none() };
                self.jump(&jump.path, jump.start..jump.end)
            }
            Message::Show(id, view) => {
                if let Some(p) = self.preview(id) {
                    if p.view != view {
                        p.view = view;
                        p.highlight = None;
                    }
                }
                self.compile();
                Task::none()
            }
            Message::ZoomTo(id, zoom) => {
                if let Some(p) = self.preview(id) {
                    p.zoom = zoom;
                }
                self.draw_pages()
            }
            Message::ZoomBy(id, factor) => {
                let mut to = Task::none();
                if let Some(p) = self.preview(id) {
                    let old = p.scale();
                    p.zoom = Zoom::By((old * 72.0 / 96.0 * factor).clamp(0.2, 6.0));
                    // Keep the middle of what is seen in the middle.
                    let k = p.scale() / old;
                    let mid = |o: f32, v: f32| ((o + v / 2.0) * k - v / 2.0).max(0.0);
                    p.scrolled = Some(Instant::now());
                    p.offset = Vector::new(mid(p.offset.x, p.size.width), mid(p.offset.y, p.size.height));
                    to = operation::scroll_to(p.scroll_id(), operation::AbsoluteOffset { x: Some(p.offset.x), y: Some(p.offset.y) });
                }
                Task::batch([to, self.draw_pages()])
            }
            Message::ClosePreview(id) => {
                self.previews.retain(|p| p.id != id);
                self.settings.previews = self.previews.len();
                self.settings.code |= self.previews.is_empty();
                self.settings.ratios.truncate(1);
                self.arrange();
                self.keep_settings()
            }
            Message::Resize(e) => {
                self.resized(e);
                Task::none()
            }

            Message::Needle(n) => {
                self.find.needle = n;
                self.search();
                // Go to the first match from where the cursor is.
                let first = self.doc().and_then(|d| self.find.found.iter().find(|r| r.start >= d.buffer.selection().start).or(self.find.found.first())).cloned();
                if let (Some(r), Some(d)) = (first, self.doc_mut()) {
                    d.buffer.select(r);
                    return self.moved();
                }
                Task::none()
            }
            Message::With(w) => {
                self.find.with = w;
                Task::none()
            }
            Message::FindNext => self.find_next(false),
            Message::ReplaceOne => {
                let with = self.find.with.clone();
                let found = self.find.found.clone();
                if let Some(d) = self.doc_mut() {
                    let sel = d.buffer.selection();
                    if found.contains(&sel) {
                        d.buffer.replace(sel, &with);
                        let edited = self.edited();
                        return Task::batch([edited, self.find_next(false)]);
                    }
                }
                self.find_next(false)
            }
            Message::ReplaceAll => {
                let (with, found) = (self.find.with.clone(), self.find.found.clone());
                if let Some(d) = self.doc_mut().filter(|_| !found.is_empty()) {
                    d.buffer.replace_all(&found, &with);
                    self.status = Some((format!("Replaced {}", found.len()), false));
                    return self.edited();
                }
                Task::none()
            }
            Message::CloseFind => {
                self.find.open = false;
                self.search();
                focus()
            }

            Message::Accept(i) => {
                let t = self.accept(i);
                Task::batch([t, focus()])
            }
            Message::Jump(path, range) => self.jump(&path, range),
            Message::Fix(path, range, with) => self.fix(&path, range, &with),

            Message::CloseDialog => {
                // The setup runs to its end once it has begun.
                // A report on its way is waited for.
                if !matches!(&self.dialog, Some(Dialog::SetUp(s)) if s.is_running()) && !matches!(&self.dialog, Some(Dialog::Report(r)) if r.sending) {
                    if let Some(Dialog::Report(r)) = self.dialog.take() {
                        // What was written is there when it opens again.
                        self.draft = Some(r).filter(|r| !r.crashed && !matches!(r.stage, report::Stage::Filed(_)));
                    }
                }
                Task::batch([focus(), self.keep_settings()])
            }
            Message::Field(text) => {
                match &mut self.dialog {
                    Some(Dialog::Line(l)) => *l = text,
                    Some(Dialog::Name { name, error, .. }) => {
                        *name = text;
                        *error = None;
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::Submit => self.submit(),
            Message::SaveThen(save) => {
                let Some(Dialog::Unsaved(after)) = self.dialog.take() else { return Task::none() };
                if !save {
                    return self.discard(after);
                }
                match self.unsaved(&after).first() {
                    // Comes back here for the next one.
                    Some(id) => {
                        let id = *id;
                        self.active = Some(id);
                        let named: Vec<u64> = self.unsaved(&after).into_iter().filter(|i| self.docs.iter().any(|d| d.id == *i && !d.untitled)).collect();
                        for n in named {
                            if !self.write(n, false) {
                                return Task::none();
                            }
                        }
                        match self.unsaved(&after).first().copied() {
                            Some(untitled) => self.save(untitled, true, Some(after)),
                            None => self.discard(after),
                        }
                    }
                    None => self.discard(after),
                }
            }
            Message::Template(id) => {
                let Some(t) = rastrum_ide::templates::template(id) else { return Task::none() };
                // Into the file that has nothing in it, or a new one.
                if self.dialog.is_none() && self.doc().is_some_and(|d| d.buffer.text().trim().is_empty()) {
                    let all = 0..self.doc().map_or(0, |d| d.buffer.text().len());
                    let insert = self.insert_snippet(t.snippet, all);
                    return Task::batch([insert, focus()]);
                }
                self.new_score(t.snippet)
            }
            Message::Accent(a) => {
                self.accent = a.to_string();
                self.settings.accent = a;
                self.keep_settings()
            }
            Message::BarNumbers(which) => {
                self.settings.inlay_hints.bar_numbers = which.into();
                self.mark();
                self.keep_settings()
            }
            Message::BarPrefix(t) => {
                self.settings.inlay_hints.bar_prefix = t;
                self.mark();
                self.keep_settings()
            }
            Message::AccentText(t) => {
                self.accent = t;
                match theme::Accent::parse(&self.accent) {
                    Some(a) => {
                        self.settings.accent = a;
                        self.keep_settings()
                    }
                    None => Task::none(),
                }
            }
            Message::CodeFont(f) => {
                self.settings.code_font = f;
                self.measure();
                self.reveal_cursor();
                self.keep_settings()
            }
            Message::CodeSize(s) => {
                self.settings.code_size = s.clamp(8.0, 40.0).round();
                self.measure();
                self.reveal_cursor();
                self.keep_settings()
            }
            Message::AutoSave(mode) => {
                self.settings.auto_save = mode;
                // What waited to be saved need not wait any more.
                let all: Vec<u64> = self.docs.iter().map(|d| d.id).collect();
                self.auto_save(&all);
                self.keep_settings()
            }
            Message::AutoSaveDelay(ms) => {
                self.settings.auto_save_delay = ms.clamp(500, 60_000);
                self.keep_settings()
            }
            Message::SaveDue(id) => self.save_due(id),
            Message::Report(m) => self.reporting(m),
            Message::CreateScore => self.create_score(),
            Message::Wizard(m) => match &mut self.dialog {
                Some(Dialog::Wizard(w)) => w.update(m).map(Message::Wizard),
                _ => Task::none(),
            },
            Message::SetUp(m) => match &mut self.dialog {
                Some(Dialog::SetUp(s)) => s.update(m).map(Message::SetUp),
                _ => Task::none(),
            },

            Message::Import(path) => {
                self.busy += 1;
                self.status = Some((format!("Importing {}…", path.file_name().unwrap_or_default().to_string_lossy()), false));
                let from = path.clone();
                background(move || session::import(&path), move |r| Message::Imported(from.clone(), r.and_then(|r| r)))
            }
            Message::Imported(from, result) => {
                self.busy = self.busy.saturating_sub(1);
                match result {
                    Ok(i) => self.imported(&from, &i.source, &i.notes),
                    Err(e) => {
                        self.status = Some((e, true));
                        Task::none()
                    }
                }
            }
            Message::Picked(path) => path.map_or_else(Task::none, |p| {
                // A file of another program, opened or dropped on the window.
                if session::is_import(&p) {
                    return self.receive(Message::Import(p));
                }
                if self.explorer.root.is_none() {
                    self.set_folder(project_folder(&p));
                }
                self.open(&p)
            }),
            Message::Opened(paths) => Task::batch(paths.into_iter().map(|p| self.receive(if p.is_dir() { Message::Folder(p) } else { Message::Picked(Some(p)) }))),
            Message::PickedFolder(path) => path.map_or_else(Task::none, |p| self.receive(Message::Folder(p))),
            Message::Folder(p) => {
                self.set_folder(Some(p.clone()));
                if !self.settings.explorer {
                    self.settings.explorer = true;
                    self.arrange();
                }
                // Open the project's main file if nothing is open yet.
                if self.docs.is_empty() {
                    if let Some(main) = main_file(&p) {
                        return self.open(&main);
                    }
                }
                self.keep_settings()
            }
            Message::SavedAs(id, Some(path), then) => self.saved_as(id, path, then),
            Message::SavedAs(..) => Task::none(),
            Message::Export(view, format) => {
                self.popped = None;
                self.export(view, format)
            }
            Message::ExportTo(path, view, format, Some(out)) => {
                self.busy += 1;
                self.status = Some((format!("Exporting {}…", out.file_name().unwrap_or_default().to_string_lossy()), false));
                let what = format!("{} of {}", match format { "musicxml" | "mxl" => "MusicXML".into(), "mid" => "MIDI".into(), f => f.to_uppercase() }, view_name(&view));
                background(move || session::export(&path, &view, &out, format), move |r| Message::Exported(what.clone(), r.and_then(|r| r)))
            }
            Message::ExportTo(..) => Task::none(),
            Message::Exported(what, r) => {
                self.exported = Some((what, r.clone()));
                self.busy = self.busy.saturating_sub(1);
                self.status = Some(match r {
                    Ok(files) if files.len() > 1 => (format!("Wrote {} files, such as {}", files.len(), files[0].display()), false),
                    Ok(files) => (format!("Wrote {}", files.first().map(|f| f.display().to_string()).unwrap_or_default()), false),
                    Err(e) if e.is_empty() => ("The score has errors: see the problems".into(), true),
                    Err(e) => (e.lines().next().unwrap_or_default().to_string(), true),
                });
                self.explorer.refresh();
                Task::none()
            }
            Message::Pasted(text) => match text {
                Some(t) => {
                    if let Some(d) = self.doc_mut() {
                        d.buffer.insert(&t);
                    }
                    self.list = None;
                    self.edited()
                }
                None => Task::none(),
            },
            Message::OpenLink(url) => {
                if url.starts_with("http") {
                    if let Err(e) = open::that_detached(&url) {
                        self.status = Some((format!("Cannot open {url}: {e}"), true));
                    }
                }
                Task::none()
            }

            Message::Window(id, e) => match e {
                WindowEvent::Opened(size) => {
                    self.window = Some(id);
                    self.settings.window = (size.width, size.height);
                    let handle = window::run(id, raw_handle).map(Message::Handle);
                    Task::batch([handle, window::scale_factor(id).map(move |f| Message::Window(id, WindowEvent::Rescaled(f))), focus()])
                }
                WindowEvent::Resized(size) => {
                    self.settings.window = (size.width, size.height);
                    Task::none()
                }
                WindowEvent::Rescaled(f) => {
                    self.factor = f;
                    self.draw_pages()
                }
                WindowEvent::Unfocused => {
                    if self.settings.auto_save == AutoSave::OnWindowChange {
                        let all: Vec<u64> = self.docs.iter().map(|d| d.id).collect();
                        self.auto_save(&all);
                    }
                    self.left_code(None);
                    Task::none()
                }
                WindowEvent::Close => self.go_on(After::Quit),
                WindowEvent::Dropped(path) => self.receive(if path.is_dir() { Message::Folder(path) } else { Message::Picked(Some(path)) }),
            },
            Message::Handle(h) => {
                native::attach((h != 0).then_some(h));
                Task::none()
            }
            Message::Mode(m) => {
                self.system = m;
                self.draw_pages()
            }
        }
    }

    /// A key no widget took.
    fn key(&mut self, event: keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed { key, physical_key, modifiers, .. } = event else { return Task::none() };
        if key == keyboard::Key::Named(keyboard::key::Named::Escape) {
            if self.menu.take().is_some() || self.popped.take().is_some() {
                return Task::none();
            }
            return self.receive(if self.dialog.is_some() { Message::CloseDialog } else { Message::CloseFind });
        }
        if key == keyboard::Key::Named(keyboard::key::Named::Enter) && matches!(self.dialog, Some(Dialog::Unsaved(_))) {
            return self.receive(Message::SaveThen(true));
        }
        if key == keyboard::Key::Named(keyboard::key::Named::Tab) && self.dialog.is_some() {
            return if modifiers.shift() { operation::focus_previous() } else { operation::focus_next() };
        }
        match menu::shortcut(&key, physical_key, modifiers) {
            Some(c) if self.dialog.is_none() || c == Command::Quit => self.run(c),
            _ => Task::none(),
        }
    }

    fn submit(&mut self) -> Task<Message> {
        match self.dialog.take() {
            Some(Dialog::Line(l)) => {
                let mut it = l.split(':').map(|n| n.trim().parse::<usize>().ok());
                if let (Some(Some(line)), Some(d)) = (it.next(), self.doc_mut()) {
                    let at = d.buffer.offset(line.saturating_sub(1), it.next().flatten().unwrap_or(1).saturating_sub(1));
                    d.buffer.place(at, false);
                    let moved = self.moved();
                    return Task::batch([moved, focus()]);
                }
                focus()
            }
            Some(Dialog::Name { folder, make_folder, rename, name, .. }) => {
                let done = make(&folder, make_folder, rename.as_deref(), name.trim());
                match done {
                    Ok(path) => {
                        if let Some(old) = rename {
                            // Open files follow their new names.
                            for d in &mut self.docs {
                                if let Ok(rest) = d.path.strip_prefix(&old) {
                                    let to = if rest.as_os_str().is_empty() { path.clone() } else { path.join(rest) };
                                    session::set_text(&d.path, None);
                                    d.path = to;
                                    session::set_text(&d.path, Some(d.buffer.text().to_string()));
                                }
                            }
                            self.explorer.refresh();
                            return self.switched();
                        }
                        self.explorer.reveal(&path);
                        self.explorer.refresh();
                        if make_folder { Task::none() } else { self.open(&path) }
                    }
                    Err(e) => {
                        self.dialog = Some(Dialog::Name { folder, make_folder, rename, name, error: Some(e) });
                        Task::none()
                    }
                }
            }
            other => {
                self.dialog = other;
                Task::none()
            }
        }
    }
}

/// Create or rename a file or folder; nothing is ever replaced.
fn make(folder: &Path, make_folder: bool, rename: Option<&Path>, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains(['/', '\\']) || matches!(name, "." | "..") {
        return Err("Write a name, without slashes".into());
    }
    let path = folder.join(name);
    if rename == Some(&path) {
        return Ok(path);
    }
    if path.exists() {
        return Err(format!("{name} already exists"));
    }
    let done = match rename {
        Some(old) => std::fs::rename(old, &path),
        None if make_folder => std::fs::create_dir(&path),
        None => std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map(drop),
    };
    done.map_err(|e| e.to_string()).map(|()| path)
}

/// A view in words.
fn view_name(v: &View) -> String {
    match v {
        View::File => "the file".into(),
        View::Score => "the full score".into(),
        View::Part(p) => format!("the part {p}"),
        View::Layout(l) => format!("the layout {l}"),
    }
}

fn focus() -> Task<Message> {
    operation::focus(EDITOR)
}

/// Look after this long whether to save a file.
fn wait(id: u64, time: Duration) -> Task<Message> {
    background(move || std::thread::sleep(time), move |_| Message::SaveDue(id))
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// The folder of the project a file is in: that of its `rastrum.toml`, else
/// its own.
fn project_folder(file: &Path) -> Option<PathBuf> {
    let file = canonical(file);
    file.ancestors().skip(1).find(|d| d.join("rastrum.toml").is_file()).or(file.parent()).map(Path::to_path_buf)
}

/// The main file of the project in a folder, or its only score.
fn main_file(folder: &Path) -> Option<PathBuf> {
    let scores: Vec<PathBuf> = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| session::is_score(p)).collect();
    let first = scores.first()?;
    if folder.join("rastrum.toml").is_file() {
        // The project of any of its files names its main file.
        return Some(session::main_file(first));
    }
    (scores.len() == 1).then(|| first.clone())
}

fn watch(tx: iced::futures::channel::mpsc::UnboundedSender<BTreeSet<PathBuf>>) -> Option<notify::RecommendedWatcher> {
    let (raw, events) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
    let watcher = notify::recommended_watcher(raw).map_err(|e| eprintln!("cannot watch files: {e}")).ok()?;
    std::thread::spawn(move || {
        // A burst of changes (a program writing a file) is told as one.
        while let Ok(first) = events.recv() {
            let mut all = vec![first];
            while let Ok(e) = events.recv_timeout(std::time::Duration::from_millis(60)) {
                all.push(e);
            }
            let paths: BTreeSet<PathBuf> = all.into_iter().flatten().filter(|e| !e.kind.is_access()).flat_map(|e| e.paths).filter(|p| !p.to_string_lossy().ends_with(".rastrum-save")).map(|p| canonical(&p)).collect();
            if !paths.is_empty() && tx.unbounded_send(paths).is_err() {
                return;
            }
        }
    });
    Some(watcher)
}

fn raw_handle(w: &dyn iced::window::Window) -> isize {
    use iced::window::raw_window_handle::RawWindowHandle;
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

fn leak(name: &str) -> &'static str {
    static NAMES: std::sync::Mutex<Option<HashMap<String, &'static str>>> = std::sync::Mutex::new(None);
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    names.get_or_insert_with(HashMap::new).entry(name.to_string()).or_insert_with(|| Box::leak(name.to_string().into_boxed_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The editor with this file open, in a folder of its own.
    fn editing(name: &str, mode: AutoSave) -> (App, PathBuf) {
        let folder = std::env::temp_dir().join(format!("rastrum-auto-save-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        // The same for every test, and never the settings of who runs them.
        std::env::set_var("RASTRUM_EDITOR_CONFIG", std::env::temp_dir().join(format!("rastrum-auto-save-{}", std::process::id())));
        let file = canonical(&folder).join("a.ras");
        std::fs::write(&file, "c4\r\n").unwrap();
        let (mut app, _) = App::new(std::slice::from_ref(&file));
        app.dialog = None;
        app.settings.auto_save = mode;
        (app, file)
    }

    fn write(app: &mut App, text: &str) {
        let _ = app.update(Message::Code(Action::Type(text.into())));
    }

    fn on_disk(file: &Path) -> String {
        std::fs::read_to_string(file).unwrap()
    }

    fn window(app: &mut App, e: WindowEvent) {
        let _ = app.update(Message::Window(window::Id::unique(), e));
    }

    #[test]
    fn off_saves_nothing() {
        let (mut app, file) = editing("off", AutoSave::Off);
        write(&mut app, "d");
        let _ = app.update(Message::Code(Action::Blurred));
        window(&mut app, WindowEvent::Unfocused);
        assert_eq!(on_disk(&file), "c4\r\n");
        window(&mut app, WindowEvent::Close);
        assert!(matches!(app.dialog, Some(Dialog::Unsaved(After::Quit))));
    }

    #[test]
    fn saves_once_typing_stops() {
        let (mut app, file) = editing("delay", AutoSave::AfterDelay);
        let id = app.active.unwrap();
        write(&mut app, "d");
        // Typed too short a while ago: it waits on.
        let _ = app.update(Message::SaveDue(id));
        assert!(app.docs[0].timed && app.docs[0].buffer.is_dirty());
        app.docs[0].edited = Instant::now().checked_sub(Duration::from_secs(2)).unwrap();
        let _ = app.update(Message::SaveDue(id));
        assert!(!app.docs[0].timed && !app.docs[0].buffer.is_dirty());
        assert_eq!(on_disk(&file), "dc4\r\n");
        // Word of that comes after more was typed: no conflict.
        write(&mut app, "e");
        let _ = app.update(Message::FilesChanged([file].into()));
        assert!(!app.docs[0].conflict && app.docs[0].buffer.is_dirty());
    }

    #[test]
    fn saves_when_the_focus_goes() {
        let (mut app, file) = editing("focus", AutoSave::OnFocusChange);
        write(&mut app, "d");
        assert_eq!(on_disk(&file), "c4\r\n");
        let _ = app.update(Message::Code(Action::Blurred));
        assert_eq!(on_disk(&file), "dc4\r\n");
        write(&mut app, "e");
        let _ = app.update(Message::Run(Command::NewEmpty));
        assert_eq!(on_disk(&file), "dec4\r\n", "another tab");

        let (mut app, file) = editing("window", AutoSave::OnWindowChange);
        write(&mut app, "d");
        let _ = app.update(Message::Code(Action::Blurred));
        assert_eq!(on_disk(&file), "c4\r\n");
        window(&mut app, WindowEvent::Unfocused);
        assert_eq!(on_disk(&file), "dc4\r\n");
    }

    #[test]
    fn never_over_what_another_program_did() {
        let (mut app, file) = editing("conflict", AutoSave::OnFocusChange);
        write(&mut app, "d");
        std::fs::write(&file, "g2\n").unwrap();
        let _ = app.update(Message::Code(Action::Blurred));
        assert_eq!(on_disk(&file), "g2\n");
        assert!(app.docs[0].conflict);
        window(&mut app, WindowEvent::Close);
        assert!(matches!(app.dialog, Some(Dialog::Unsaved(_))), "asks");
        app.dialog = None;
        // Keep mine: from now on it is saved again.
        let _ = app.update(Message::Reload(app.docs[0].id, false));
        let _ = app.update(Message::Code(Action::Blurred));
        assert_eq!(on_disk(&file), "dc4\r\n");

        write(&mut app, "e");
        std::fs::remove_file(&file).unwrap();
        let _ = app.update(Message::Code(Action::Blurred));
        assert!(!file.exists() && app.docs[0].buffer.is_dirty());
    }

    #[test]
    fn a_new_score_still_asks_where() {
        let (mut app, file) = editing("new", AutoSave::AfterDelay);
        write(&mut app, "d");
        let _ = app.update(Message::Run(Command::CloseTab));
        assert!(app.docs.is_empty() && app.dialog.is_none());
        assert_eq!(on_disk(&file), "dc4\r\n", "saved as it closes");
        let _ = app.update(Message::Run(Command::NewEmpty));
        write(&mut app, "c");
        assert!(!app.docs[0].timed);
        window(&mut app, WindowEvent::Close);
        assert!(matches!(app.dialog, Some(Dialog::Unsaved(_))));
        assert!(!app.docs[0].path.exists());
    }

    #[test]
    fn the_menu_turns_it_on_and_off() {
        let (mut app, file) = editing("menu", AutoSave::Off);
        write(&mut app, "d");
        let _ = app.update(Message::Run(Command::AutoSave));
        assert_eq!(app.state(Command::AutoSave), (true, Some(true)));
        assert_eq!((app.settings.auto_save, on_disk(&file)), (AutoSave::AfterDelay, "dc4\r\n".into()));
        let _ = app.update(Message::Run(Command::AutoSave));
        assert_eq!(app.settings.auto_save, AutoSave::Off);
    }
    fn wizard(app: &mut App, all: impl IntoIterator<Item = wizard::Message>) {
        for m in all {
            let _ = app.update(Message::Wizard(m));
        }
    }

    #[test]
    fn the_wizard_fills_an_empty_file() {
        use wizard::Message as W;
        let (mut app, file) = editing("wizard-file", AutoSave::Off);
        // One that has something in it is left alone.
        let _ = app.update(Message::Run(Command::New));
        let place = file.parent().unwrap().display().to_string();
        let name = file.file_stem().unwrap().to_string_lossy().to_string();
        wizard(&mut app, [W::Text("vn.pf".into()), W::Place(place), W::FileName(name)]);
        let _ = app.update(Message::CreateScore);
        assert!(matches!(&app.dialog, Some(Dialog::Wizard(w)) if w.problem.as_ref().is_some_and(|p| p.contains("exists"))));
        assert_eq!(on_disk(&file), "c4\r\n");
        let _ = app.update(Message::CloseDialog);

        let _ = app.update(Message::Run(Command::SelectAll));
        let _ = app.update(Message::Code(Action::Delete { word: false }));
        assert!(app.blank().is_some());
        let _ = app.update(Message::Run(Command::New));
        wizard(&mut app, [W::Text("vn.pf".into()), W::Title("Sonata".into())]);
        let _ = app.update(Message::CreateScore);
        assert!(app.dialog.is_none());
        assert_eq!(app.docs.len(), 1);
        assert!(app.docs[0].buffer.text().contains("#part(violin)") && !app.docs[0].buffer.is_dirty());
        assert_eq!(on_disk(&file), app.docs[0].buffer.text());
        let _ = app.update(Message::Run(Command::Undo));
        assert!(app.docs[0].buffer.text().trim().is_empty(), "it can be undone");
    }

    #[test]
    fn the_wizard_makes_a_project() {
        use wizard::Message as W;
        let (mut app, file) = editing("wizard-project", AutoSave::Off);
        let folder = file.parent().unwrap().join("projects");
        let _ = std::fs::remove_dir_all(&folder);
        let _ = app.update(Message::Run(Command::NewEmpty));
        assert_eq!(app.docs.len(), 2);
        let _ = app.update(Message::Run(Command::New));
        let _ = app.update(Message::CreateScore);
        assert!(matches!(app.dialog, Some(Dialog::Wizard(_))), "no one plays yet");
        wizard(&mut app, [W::Text("2222 2200 timp str".into()), W::Title("Symphony".into()), W::Place(folder.display().to_string())]);
        let _ = app.update(Message::CreateScore);
        let project = canonical(&folder.join("Symphony"));
        assert_eq!(app.explorer.root.as_ref(), Some(&project));
        assert_eq!(app.doc().map(|d| d.path.clone()), Some(project.join("score.ras")));
        assert_eq!(app.docs.len(), 2, "the empty score made way");
        assert_eq!(app.settings.projects.as_ref(), Some(&folder));
        assert!(project.join("parts/flute2.ras").is_file() && project.join("rastrum.toml").is_file());
        // The same again is not written over it.
        let _ = app.update(Message::Run(Command::New));
        wizard(&mut app, [W::Text("2222 2200 timp str".into()), W::Title("Symphony".into())]);
        let _ = app.update(Message::CreateScore);
        assert!(matches!(&app.dialog, Some(Dialog::Wizard(w)) if w.problem.is_some()));
    }
}

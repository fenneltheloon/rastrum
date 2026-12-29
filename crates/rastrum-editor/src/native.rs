//! The native menu bar: at the top of the screen on macOS, in the window's
//! frame on Windows. Linux windows have none, so there the editor draws one.

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use crate::menu::Command;

    /// Whether the system shows the menus.
    pub const NATIVE: bool = false;

    pub fn events() -> Option<iced::futures::channel::mpsc::UnboundedReceiver<Command>> {
        None
    }

    pub fn attach(_window: Option<isize>) {}

    pub fn sync(_dark: bool, _state: impl Fn(Command) -> (bool, Option<bool>)) {}
}

#[cfg(any(target_os = "macos", windows))]
mod platform {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use iced::futures::channel::mpsc;
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    use crate::menu::{menus, Command, Entry, Shortcut, K};

    pub const NATIVE: bool = true;

    enum Item {
        Plain(MenuItem),
        Check(CheckMenuItem),
    }

    struct Bar {
        menu: Menu,
        help: Submenu,
        items: Vec<(Command, Item)>,
        shown: HashMap<Command, (bool, Option<bool>)>,
        /// On Windows, the window it is in, and whether it is dark there.
        window: Option<isize>,
        dark: Option<bool>,
    }

    thread_local! {
        // Menus belong to the main thread, which also runs the application.
        static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
    }

    /// The commands chosen in the menus.
    pub fn events() -> Option<mpsc::UnboundedReceiver<Command>> {
        let (tx, rx) = mpsc::unbounded();
        let commands: Vec<Command> = menus().into_iter().flat_map(|m| m.entries).filter_map(|e| if let Entry::Item(c, ..) = e { Some(c) } else { None }).collect();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if let Some(c) = e.id().0.parse::<usize>().ok().and_then(|i| commands.get(i)) {
                let _ = tx.unbounded_send(*c);
            }
        }));
        Some(rx)
    }

    /// The menu bar takes a key before the text fields of the find bar and
    /// the dialogs see it, so on macOS it leaves these to them.
    fn left_to_fields(c: Command) -> bool {
        cfg!(target_os = "macos") && matches!(c, Command::Cut | Command::Copy | Command::Paste | Command::SelectAll)
    }

    fn accelerator(s: &Shortcut) -> Option<Accelerator> {
        let mut m = Modifiers::empty();
        if s.command {
            m |= if s.control() { Modifiers::CONTROL } else { Modifiers::SUPER };
        }
        if s.shift {
            m |= Modifiers::SHIFT;
        }
        if s.alt {
            m |= Modifiers::ALT;
        }
        let code: Code = match s.key {
            K::Char('/') => Code::Slash,
            K::Char('.') => Code::Period,
            K::Char(',') => Code::Comma,
            K::Char('=') => Code::Equal,
            K::Char('-') => Code::Minus,
            K::Char(c) if c.is_ascii_digit() => format!("Digit{c}").parse().ok()?,
            K::Char(c) => format!("Key{}", c.to_ascii_uppercase()).parse().ok()?,
            K::F(n) => format!("F{n}").parse().ok()?,
            K::Tab => Code::Tab,
            K::Space => Code::Space,
        };
        Some(Accelerator::new(Some(m), code))
    }

    fn build(checks: &dyn Fn(Command) -> bool) -> muda::Result<Bar> {
        let menu = Menu::new();
        let mut items = vec![];
        let mut help = None;
        let line = PredefinedMenuItem::separator;
        let mut id = 0;
        // On macOS some items stand in the menu named after the program.
        let app = Submenu::new("Rastrum", true);
        if cfg!(target_os = "macos") {
            menu.append(&app)?;
        }
        let mut moved: Vec<(Command, MenuItem)> = vec![];
        for m in menus() {
            let sub = Submenu::new(m.title, true);
            let mut pending_line = false;
            for e in &m.entries {
                match e {
                    Entry::Line => pending_line = true,
                    Entry::Item(c, label, key) => {
                        let key = key.as_ref().filter(|_| !left_to_fields(*c)).and_then(accelerator);
                        let this = id.to_string();
                        id += 1;
                        if checks(*c) {
                            let item = CheckMenuItem::with_id(this, label, true, false, key);
                            if std::mem::take(&mut pending_line) {
                                sub.append(&line())?;
                            }
                            sub.append(&item)?;
                            items.push((*c, Item::Check(item)));
                            continue;
                        }
                        let item = MenuItem::with_id(this, label, true, key);
                        items.push((*c, Item::Plain(item.clone())));
                        if cfg!(target_os = "macos") && matches!(c, Command::About | Command::Preferences | Command::Quit) {
                            moved.push((*c, item));
                            continue;
                        }
                        if std::mem::take(&mut pending_line) {
                            sub.append(&line())?;
                        }
                        sub.append(&item)?;
                    }
                }
            }
            menu.append(&sub)?;
            if m.title == "Help" {
                help = Some(sub);
            }
        }
        if cfg!(target_os = "macos") {
            let of = |c: Command| moved.iter().find(|(m, _)| *m == c).map(|(_, i)| i.clone()).expect("a menu lists it");
            app.append(&of(Command::About))?;
            app.append(&line())?;
            app.append(&of(Command::Preferences))?;
            app.append(&line())?;
            app.append(&PredefinedMenuItem::services(None))?;
            app.append(&line())?;
            app.append(&PredefinedMenuItem::hide(None))?;
            app.append(&PredefinedMenuItem::hide_others(None))?;
            app.append(&PredefinedMenuItem::show_all(None))?;
            app.append(&line())?;
            app.append(&of(Command::Quit))?;
        }
        Ok(Bar { menu, help: help.expect("a Help menu"), items, shown: HashMap::new(), window: None, dark: None })
    }

    /// Show the menus, in this window on Windows (its handle).
    pub fn attach(window: Option<isize>) {
        BAR.with(|b| {
            let mut b = b.borrow_mut();
            if b.is_none() {
                match build(&|c| crate::app::is_check(c)) {
                    Ok(bar) => *b = Some(bar),
                    Err(e) => return eprintln!("cannot make the menus: {e}"),
                }
            }
            let Some(bar) = b.as_mut() else { return };
            bar.window = window;
            #[cfg(target_os = "macos")]
            {
                bar.menu.init_for_nsapp();
                bar.help.set_as_help_menu_for_nsapp();
            }
            #[cfg(windows)]
            {
                let _ = &bar.help;
                if let Some(hwnd) = window {
                    // The handle is of the window that asked for this, on
                    // the thread that made it.
                    if let Err(e) = unsafe { bar.menu.init_for_hwnd(hwnd as _) } {
                        eprintln!("cannot show the menus: {e}");
                    }
                }
            }
        });
    }

    /// Bring every item up to date, enabled and checked or not, and the menu
    /// bar's colours on Windows. macOS has its own.
    pub fn sync(dark: bool, state: impl Fn(Command) -> (bool, Option<bool>)) {
        BAR.with(|b| {
            let mut b = b.borrow_mut();
            let Some(bar) = b.as_mut() else { return };
            if cfg!(windows) && bar.window.is_some() && bar.dark != Some(dark) {
                bar.dark = Some(dark);
                #[cfg(windows)]
                if let Some(hwnd) = bar.window {
                    let theme = if dark { muda::MenuTheme::Dark } else { muda::MenuTheme::Light };
                    if let Err(e) = unsafe { bar.menu.set_theme_for_hwnd(hwnd as _, theme) } {
                        eprintln!("cannot colour the menus: {e}");
                    }
                }
            }
            for (c, item) in &bar.items {
                let now = state(*c);
                if let Item::Check(i) = item {
                    // Choosing an item flips its mark, whatever it did.
                    if i.is_checked() != now.1.unwrap_or(false) {
                        i.set_checked(now.1.unwrap_or(false));
                    }
                }
                if bar.shown.insert(*c, now) == Some(now) {
                    continue;
                }
                match item {
                    Item::Plain(i) => i.set_enabled(now.0),
                    Item::Check(i) => i.set_enabled(now.0),
                }
            }
        });
    }
}

pub use platform::*;

/// The files opened from the Finder, which tells the program that runs
/// rather than starting another with their names.
#[cfg(target_os = "macos")]
pub fn opened() -> Option<iced::futures::channel::mpsc::UnboundedReceiver<Vec<std::path::PathBuf>>> {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    use iced::futures::channel::mpsc::{unbounded, UnboundedSender};
    use objc2::runtime::{AnyObject, Imp, Sel};
    use objc2::{msg_send, sel, MainThreadMarker};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSURL};

    static TO: OnceLock<UnboundedSender<Vec<PathBuf>>> = OnceLock::new();

    extern "C-unwind" fn open(_this: &AnyObject, _cmd: Sel, _app: &AnyObject, urls: &NSArray<NSURL>) {
        let paths = urls.iter().filter_map(|u| Some(PathBuf::from(u.path()?.to_string()))).collect();
        if let Some(to) = TO.get() {
            let _ = to.unbounded_send(paths);
        }
    }

    let (tx, rx) = unbounded();
    TO.set(tx).ok()?;
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    // The window library sets the application's delegate and has no way to
    // hear of this: add the method to it. The delegate is there already,
    // and AppKit looks for the method when it has files to open.
    unsafe {
        let delegate: *mut AnyObject = msg_send![&app, delegate];
        let class = delegate.as_ref()?.class();
        let imp: Imp = std::mem::transmute(open as extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>));
        let added = objc2::ffi::class_addMethod(class as *const _ as *mut _, sel!(application:openURLs:), imp, c"v@:@@".as_ptr());
        added.as_bool().then_some(rx)
    }
}

#[cfg(not(target_os = "macos"))]
pub fn opened() -> Option<iced::futures::channel::mpsc::UnboundedReceiver<Vec<std::path::PathBuf>>> {
    None
}

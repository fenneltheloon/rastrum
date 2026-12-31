//! The commands of the editor, the menus that list them and their keyboard
//! shortcuts. The native menu bar of macOS and Windows (`native`) and the
//! one drawn on Linux both come from [`menus`], and so do the shortcuts.

use iced::keyboard::key::{Named, Physical};
use iced::keyboard::{Key, Modifiers};

use crate::theme::Choice;

/// Everything a menu item or a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    /// The wizard.
    New,
    NewEmpty,
    NewFromTemplate,
    OpenFile,
    OpenFolder,
    Import,
    Save,
    SaveAs,
    SaveAll,
    AutoSave,
    Export(&'static str),
    ExportParts,
    CloseTab,
    Preferences,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Find,
    FindNext,
    FindPrevious,
    ToggleComment,
    Complete,
    QuickFix,
    Explorer,
    Problems,
    Layout(Layout),
    AddPreview,
    StackPreviews,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    TextLarger,
    TextSmaller,
    /// Bar numbers, pitches or durations shown in the code.
    Hints(Hints),
    FollowCursor,
    SyncScroll,
    DarkPages,
    Theme(Choice),
    GoToLine,
    Definition,
    NextProblem,
    PreviousProblem,
    NextTab,
    PreviousTab,
    Documentation,
    SetUp,
    Website,
    ReportBug,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hints {
    BarNumbers,
    Pitches,
    Durations,
}

/// What the window shows beside the explorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layout {
    Code,
    /// The code and this many previews.
    Previews(usize),
    PreviewOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// Ctrl, or ⌘ on macOS.
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: K,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K {
    Char(char),
    F(u8),
    Tab,
    Space,
}

const fn key(command: bool, shift: bool, alt: bool, key: K) -> Option<Shortcut> {
    Some(Shortcut { command, shift, alt, key })
}
const fn cmd(c: char) -> Option<Shortcut> {
    key(true, false, false, K::Char(c))
}
const fn cmd_shift(c: char) -> Option<Shortcut> {
    key(true, true, false, K::Char(c))
}
const fn cmd_alt(c: char) -> Option<Shortcut> {
    key(true, false, true, K::Char(c))
}

pub enum Entry {
    Item(Command, &'static str, Option<Shortcut>),
    Line,
}

pub struct Menu {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

pub fn menus() -> Vec<Menu> {
    use Command as C;
    use Entry::{Item, Line};
    let mac = cfg!(target_os = "macos");
    vec![
        Menu {
            title: "File",
            entries: vec![
                Item(C::New, "New Score…", cmd('n')),
                Item(C::NewEmpty, "New Empty Score", cmd_alt('n')),
                Item(C::NewFromTemplate, "New from Template…", cmd_shift('n')),
                Line,
                Item(C::OpenFile, "Open File…", cmd('o')),
                Item(C::OpenFolder, "Open Folder…", cmd_shift('o')),
                Item(C::Import, "Import…", cmd('i')),
                Line,
                Item(C::Save, "Save", cmd('s')),
                Item(C::SaveAs, "Save As…", cmd_shift('s')),
                Item(C::SaveAll, "Save All", cmd_alt('s')),
                Item(C::AutoSave, "Auto Save", None),
                Line,
                Item(C::Export("pdf"), "Export PDF…", cmd('e')),
                Item(C::Export("svg"), "Export SVG…", None),
                Item(C::Export("png"), "Export PNG…", None),
                Item(C::Export("musicxml"), "Export MusicXML…", None),
                Item(C::Export("mxl"), "Export Compressed MusicXML…", None),
                Item(C::Export("mid"), "Export MIDI…", None),
                Item(C::ExportParts, "Export Full Score and Parts", cmd_shift('e')),
                Line,
                Item(C::Preferences, if mac { "Settings…" } else { "Preferences…" }, cmd(',')),
                Line,
                Item(C::CloseTab, "Close Tab", cmd('w')),
                Item(C::Quit, if mac { "Quit Rastrum" } else { "Quit" }, cmd('q')),
            ],
        },
        Menu {
            title: "Edit",
            entries: vec![
                Item(C::Undo, "Undo", cmd('z')),
                Item(C::Redo, "Redo", if mac { cmd_shift('z') } else { cmd('y') }),
                Line,
                Item(C::Cut, "Cut", cmd('x')),
                Item(C::Copy, "Copy", cmd('c')),
                Item(C::Paste, "Paste", cmd('v')),
                Item(C::SelectAll, "Select All", cmd('a')),
                Line,
                Item(C::Find, "Find and Replace…", cmd('f')),
                Item(C::FindNext, "Find Next", key(false, false, false, K::F(3))),
                Item(C::FindPrevious, "Find Previous", key(false, true, false, K::F(3))),
                Line,
                Item(C::ToggleComment, "Toggle Comment", cmd('/')),
                Item(C::Complete, "Complete", key(true, false, false, K::Space)),
                Item(C::QuickFix, "Fix the Problem Here", cmd('.')),
            ],
        },
        Menu {
            title: "View",
            entries: vec![
                Item(C::Explorer, "Files", cmd('b')),
                Item(C::Problems, "Problems", cmd_shift('m')),
                Line,
                Item(C::Layout(Layout::Code), "Code Only", cmd('1')),
                Item(C::Layout(Layout::Previews(1)), "Code and One Preview", cmd('2')),
                Item(C::Layout(Layout::Previews(2)), "Code and Two Previews", cmd('3')),
                Item(C::Layout(Layout::PreviewOnly), "Preview Only", cmd('4')),
                Item(C::AddPreview, "Add a Preview", cmd_shift('p')),
                Item(C::StackPreviews, "Previews One Above the Other", None),
                Line,
                Item(C::ZoomIn, "Zoom In", cmd('=')),
                Item(C::ZoomOut, "Zoom Out", cmd('-')),
                Item(C::ZoomFit, "Fit Width", cmd('0')),
                Item(C::FollowCursor, "Preview Follows the Cursor", None),
                Item(C::SyncScroll, "Code Follows the Preview", None),
                Line,
                Item(C::TextLarger, "Larger Code", cmd_alt('=')),
                Item(C::TextSmaller, "Smaller Code", cmd_alt('-')),
                Item(C::Hints(Hints::BarNumbers), "Bar Numbers in the Code", None),
                Item(C::Hints(Hints::Pitches), "Pitches in the Code", None),
                Item(C::Hints(Hints::Durations), "Carried-Over Durations in the Code", None),
                Line,
                Item(C::Theme(Choice::Auto), "Automatic Theme", None),
                Item(C::Theme(Choice::Light), "Light Theme", None),
                Item(C::Theme(Choice::Dark), "Dark Theme", None),
                Item(C::DarkPages, "Dark Pages with the Dark Theme", None),
            ],
        },
        Menu {
            title: "Go",
            entries: vec![
                Item(C::GoToLine, "Go to Line…", cmd('g')),
                Item(C::Definition, "Go to Definition", key(false, false, false, K::F(12))),
                Line,
                Item(C::NextProblem, "Next Problem", key(false, false, false, K::F(8))),
                Item(C::PreviousProblem, "Previous Problem", key(false, true, false, K::F(8))),
                Line,
                Item(C::NextTab, "Next Tab", key(true, false, false, K::Tab)),
                Item(C::PreviousTab, "Previous Tab", key(true, true, false, K::Tab)),
            ],
        },
        Menu {
            title: "Help",
            entries: vec![
                Item(C::Documentation, "Documentation", key(false, false, false, K::F(1))),
                Item(C::Website, "Rastrum on GitHub", None),
                Item(C::ReportBug, "Report a Bug…", None),
                Line,
                Item(C::SetUp, "Set Up Rastrum…", None),
                Item(C::About, "About Rastrum", None),
            ],
        },
    ]
}

impl Shortcut {
    /// Ctrl even on macOS, where the system has ⌘Tab and ⌘Space itself.
    pub fn control(&self) -> bool {
        self.command && (!cfg!(target_os = "macos") || matches!(self.key, K::Tab | K::Space))
    }

    pub fn show(&self) -> String {
        let key = match self.key {
            K::Char('=') => "+".into(),
            K::Char(c) => c.to_uppercase().to_string(),
            K::F(n) => format!("F{n}"),
            K::Tab => "Tab".into(),
            K::Space => "Space".into(),
        };
        if cfg!(target_os = "macos") {
            let on = |b: bool, s: &'static str| if b { s } else { "" };
            return format!("{}{}{}{}{key}", if self.control() { "⌃" } else { "" }, on(self.alt, "⌥"), on(self.shift, "⇧"), on(self.command && !self.control(), "⌘"));
        }
        let on = |b: bool, s: &'static str| if b { s } else { "" };
        format!("{}{}{}{key}", on(self.command, "Ctrl+"), on(self.alt, "Alt+"), on(self.shift, "Shift+"))
    }

    fn is(&self, key: &Key, physical: Physical, m: Modifiers) -> bool {
        // `+` needs Shift on many keyboards.
        let plus = self.key == K::Char('=') && matches!(key.as_ref(), Key::Character("+"));
        let held = if self.control() { m.control() } else { m.command() == self.command };
        if !held || m.alt() != self.alt || (m.shift() != self.shift && !plus) {
            return false;
        }
        match self.key {
            K::F(n) => matches!(key, Key::Named(named) if function(*named) == Some(n)),
            K::Tab => matches!(key, Key::Named(Named::Tab)),
            K::Space => matches!(key, Key::Named(Named::Space)),
            K::Char(c) => plus || matches!(key.as_ref(), Key::Character(k) if k.to_lowercase() == c.to_lowercase().to_string()) || key.to_latin(physical) == Some(c),
        }
    }
}

fn function(n: Named) -> Option<u8> {
    Some(match n {
        Named::F1 => 1,
        Named::F3 => 3,
        Named::F8 => 8,
        Named::F12 => 12,
        _ => return None,
    })
}

/// The command a key press runs.
pub fn shortcut(key: &Key, physical: Physical, m: Modifiers) -> Option<Command> {
    menus().into_iter().flat_map(|m| m.entries).find_map(|e| match e {
        Entry::Item(c, _, Some(s)) if s.is(key, physical, m) => Some(c),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Code;

    #[test]
    fn no_two_commands_share_a_shortcut() {
        let mut seen: Vec<(Shortcut, &str)> = vec![];
        for e in menus().into_iter().flat_map(|m| m.entries) {
            if let Entry::Item(_, label, Some(s)) = e {
                if let Some((_, other)) = seen.iter().find(|(o, _)| *o == s) {
                    panic!("{} runs both {other} and {label}", s.show());
                }
                seen.push((s, label));
            }
        }
    }

    #[test]
    fn keys_find_their_commands() {
        let press = |c: &str, code: Code, m: Modifiers| shortcut(&Key::Character(c.into()), Physical::Code(code), m);
        let command = Modifiers::COMMAND;
        assert_eq!(press("s", Code::KeyS, command), Some(Command::Save));
        assert_eq!(press("S", Code::KeyS, command | Modifiers::SHIFT), Some(Command::SaveAs));
        assert_eq!(press("+", Code::Equal, command | Modifiers::SHIFT), Some(Command::ZoomIn));
        assert_eq!(press("ы", Code::KeyS, command), Some(Command::Save), "a Cyrillic keyboard");
        assert_eq!(press("s", Code::KeyS, Modifiers::empty()), None);
    }
}

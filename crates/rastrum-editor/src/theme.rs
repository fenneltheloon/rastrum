//! The editor's colours, light and dark.

use iced::theme::{Mode, Palette};
use iced::{color, Color, Theme};
use rastrum_core::Severity;

use crate::highlight::Token;

/// Which colours to use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    /// As the system is set, and changing with it.
    #[default]
    Auto,
    Light,
    Dark,
}

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::Auto, Choice::Light, Choice::Dark];

    pub fn is_dark(self, system: Mode) -> bool {
        match self {
            Choice::Auto => system == Mode::Dark,
            Choice::Light => false,
            Choice::Dark => true,
        }
    }
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Choice::Auto => "Automatic",
            Choice::Light => "Light",
            Choice::Dark => "Dark",
        })
    }
}

/// The colours iced's own widgets do not have.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub dark: bool,
    /// Behind the source.
    pub code: Color,
    /// Behind the menu bar, the explorer, tabs and panels.
    pub panel: Color,
    /// Behind the pages of a preview.
    pub desk: Color,
    /// Menus and dialogs.
    pub raised: Color,
    pub border: Color,
    /// Around menus, dialogs and pages, which lie on top.
    pub edge: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub hover: Color,
    pub current_line: Color,
    pub selection: Color,
    pub found: Color,
    pub error: Color,
    pub warning: Color,
    pub info: Color,
}

const LIGHT: Colors = Colors {
    dark: false,
    code: color!(0xffffff),
    panel: color!(0xf4f4f2),
    desk: color!(0xe4e4e1),
    raised: color!(0xfcfcfb),
    border: color!(0xd6d6d2),
    edge: color!(0xb9bab6),
    text: color!(0x24252a),
    muted: color!(0x6d6f78),
    accent: color!(0x2563eb),
    hover: color!(0xe4e6ec),
    current_line: color!(0xf5f7fb),
    selection: color!(0xc9dcfb),
    found: color!(0xfbe7a6),
    error: color!(0xc62828),
    warning: color!(0xb26a00),
    info: color!(0x2563eb),
};

const DARK: Colors = Colors {
    dark: true,
    code: color!(0x1e1f22),
    panel: color!(0x27282c),
    desk: color!(0x17181a),
    raised: color!(0x2f3136),
    border: color!(0x3c3e44),
    edge: color!(0x565962),
    text: color!(0xdcdde1),
    muted: color!(0x969aa5),
    accent: color!(0x6c9ffb),
    hover: color!(0x3a3d44),
    current_line: color!(0x26282d),
    selection: color!(0x2f4a78),
    found: color!(0x5c4d1c),
    error: color!(0xf47174),
    warning: color!(0xe5b567),
    info: color!(0x6c9ffb),
};

pub fn colors(dark: bool) -> Colors {
    if dark { DARK } else { LIGHT }
}

/// The colours of the theme a widget is drawn with.
pub fn of(theme: &Theme) -> Colors {
    colors(theme.extended_palette().is_dark)
}

/// iced's theme for its widgets.
pub fn theme(dark: bool) -> Theme {
    let c = colors(dark);
    let name = if dark { "Rastrum dark" } else { "Rastrum light" };
    Theme::custom(name, Palette { background: c.panel, text: c.text, primary: c.accent, success: if dark { color!(0x7cc38a) } else { color!(0x2e7d32) }, warning: c.warning, danger: c.error })
}

impl Colors {
    pub fn token(&self, t: Token) -> Color {
        let (light, dark) = match t {
            Token::Text => (self.text, self.text),
            Token::Comment => (color!(0x7a7f87), color!(0x7f848e)),
            Token::Keyword => (color!(0x8b2fb8), color!(0xc792ea)),
            Token::Command => (color!(0x1f5fbf), color!(0x82aaff)),
            Token::Pitch => (color!(0x24252a), color!(0xe6e7ea)),
            Token::Number => (color!(0x1b7a6e), color!(0x80cbc4)),
            Token::Operator => (color!(0xb0472a), color!(0xf0957a)),
            Token::Barline => (color!(0x8a8d96), color!(0x8f94a0)),
            Token::Str => (color!(0x3d7a2a), color!(0xa5d18a)),
            Token::Name => (color!(0x9a5b00), color!(0xf2c879)),
            Token::Option => (color!(0x55606e), color!(0xaab4c4)),
            Token::Dynamic => (color!(0xb3225e), color!(0xf48fb1)),
            Token::Punctuation => (color!(0x5d616b), color!(0xa3a8b4)),
            Token::Invalid => (self.error, self.error),
        };
        if self.dark { dark } else { light }
    }

    pub fn severity(&self, s: Severity) -> Color {
        match s {
            Severity::Error => self.error,
            Severity::Warning => self.warning,
            Severity::Info => self.info,
        }
    }
}

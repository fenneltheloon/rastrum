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

/// The accent colour as it was chosen: the theme lightens or darkens it until
/// it can be read. Kept as `#rrggbb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent(pub [u8; 3]);

impl Accent {
    /// The first is the default, the blue of the layout lines in the logo.
    pub const ALL: [(&'static str, Accent); 9] = [
        ("Blue", Accent([0x2a, 0x74, 0xad])),
        ("Teal", Accent([0x1b, 0x7a, 0x6e])),
        ("Green", Accent([0x2f, 0x7d, 0x4f])),
        ("Brass", Accent([0x9a, 0x7b, 0x33])),
        ("Orange", Accent([0xb8, 0x54, 0x1e])),
        ("Red", Accent([0xb0, 0x35, 0x2b])),
        ("Pink", Accent([0xb3, 0x2f, 0x72])),
        ("Violet", Accent([0x6a, 0x4b, 0xb0])),
        ("Gray", Accent([0x6b, 0x6e, 0x76])),
    ];

    /// `#rrggbb` or `#rgb`, with or without the `#`.
    pub fn parse(s: &str) -> Option<Accent> {
        let s = s.trim();
        let s = s.strip_prefix('#').unwrap_or(s);
        if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let part = |i: usize| match s.len() {
            6 => u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok(),
            3 => u8::from_str_radix(&s[i..i + 1], 16).ok().map(|d| d * 17),
            _ => None,
        };
        Some(Accent([part(0)?, part(1)?, part(2)?]))
    }

    /// As it shows in the light or the dark theme.
    pub fn color(self, dark: bool) -> Color {
        let [r, g, b] = self.0;
        legible(Color::from_rgb8(r, g, b), dark)
    }
}

impl Default for Accent {
    fn default() -> Self {
        Accent::ALL[0].1
    }
}

impl std::fmt::Display for Accent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl serde::Serialize for Accent {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Accent {
    /// The default for what is not a colour, to keep the other settings.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(v.as_str().and_then(Accent::parse).unwrap_or_default())
    }
}

/// `c` with only its lightness changed, as little as it takes to read it on
/// the panels of the theme (a contrast of 4.5, as WCAG asks of text).
pub fn legible(c: Color, dark: bool) -> Color {
    let panel = colors(dark).panel;
    let light = (c.r.max(c.g).max(c.b) + c.r.min(c.g).min(c.b)) / 2.0;
    let room = |l: f32| 1.0 - (2.0 * l - 1.0).abs();
    let at = |l: f32| {
        // The same hue and saturation at another lightness.
        let scale = if room(light) > 0.0 { room(l) / room(light) } else { 0.0 };
        let part = |v: f32| (l + (v - light) * scale).clamp(0.0, 1.0);
        Color::from_rgb(part(c.r), part(c.g), part(c.b))
    };
    let step = if dark { 0.01 } else { -0.01 };
    let mut l = light;
    let mut out = c;
    while out.relative_contrast(panel) < 4.5 && (0.0..=1.0).contains(&l) {
        l += step;
        out = at(l);
    }
    out
}

fn mix(a: Color, b: Color, share: f32) -> Color {
    let part = |a: f32, b: f32| a + (b - a) * share;
    Color::from_rgb(part(a.r, b.r), part(a.g, b.g), part(a.b, b.b))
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
    accent: color!(0x2a74ad),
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
    accent: color!(0x7db9e0),
    hover: color!(0x3a3d44),
    current_line: color!(0x26282d),
    selection: color!(0x2f4a78),
    found: color!(0x5c4d1c),
    error: color!(0xf47174),
    warning: color!(0xe5b567),
    info: color!(0x6c9ffb),
};

/// The colours with the default accent, for what does not show the accent.
pub fn colors(dark: bool) -> Colors {
    if dark { DARK } else { LIGHT }
}

/// The colours of the theme a widget is drawn with.
pub fn of(theme: &Theme) -> Colors {
    let c = colors(theme.extended_palette().is_dark);
    let accent = theme.palette().primary;
    // Fainter for the palest accents, or the text would not stand out.
    let mut share = if c.dark { 0.38 } else { 0.25 };
    let mut selection = mix(c.code, accent, share);
    while c.text.relative_contrast(selection) < 4.5 && share > 0.0 {
        share -= 0.02;
        selection = mix(c.code, accent, share);
    }
    Colors { accent, selection, ..c }
}

/// iced's theme for its widgets.
pub fn theme(dark: bool, accent: Accent) -> Theme {
    let c = colors(dark);
    let name = if dark { "Rastrum dark" } else { "Rastrum light" };
    Theme::custom(name, Palette { background: c.panel, text: c.text, primary: accent.color(dark), success: if dark { color!(0x7cc38a) } else { color!(0x2e7d32) }, warning: c.warning, danger: c.error })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_are_read_and_written() {
        assert_eq!(Accent::parse("#2A74ad"), Some(Accent::default()));
        assert_eq!(Accent::parse(" f80 "), Some(Accent([0xff, 0x88, 0x00])));
        for bad in ["", "#", "#12", "#12345", "blue", "#ééé", "+12345"] {
            assert_eq!(Accent::parse(bad), None, "{bad}");
        }
        assert_eq!(Accent([1, 2, 255]).to_string(), "#0102ff");
    }

    #[test]
    fn any_accent_can_be_read_on_both_themes() {
        let extremes = [[0, 0, 0], [255, 255, 255], [255, 255, 0], [0, 0, 255], [128, 128, 128]].map(Accent);
        for a in Accent::ALL.into_iter().map(|(_, a)| a).chain(extremes) {
            for dark in [false, true] {
                let c = of(&theme(dark, a));
                assert_eq!(c.dark, dark);
                assert!(c.accent.relative_contrast(c.panel) >= 4.5, "{a} dark: {dark}");
                assert!(c.text.relative_contrast(c.selection) >= 4.5, "text selected in {a} dark: {dark}");
            }
        }
    }
}

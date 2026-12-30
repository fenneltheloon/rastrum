//! The logo, with its code lines and guides in the accent colour. See
//! `docs/design/logo.typ`.

use iced::widget::svg::{Handle, Svg};
use iced::{Color, Theme};

use crate::theme;

/// From layout to finished print, for 420 pixels or more.
const PLAN: [&str; 2] = [include_str!("../../../assets/logo/rastrum-logo-plan.svg"), include_str!("../../../assets/logo/rastrum-logo-plan-dark.svg")];
/// In solid ink with the short r, for medium sizes.
const SOLID: [&str; 2] = [include_str!("../../../assets/logo/rastrum-logo-short.svg"), include_str!("../../../assets/logo/rastrum-logo-short-dark.svg")];
/// The colours of the files, on the root element.
const DRAWN: [&str; 2] = [r##"color="#2A74AD""##, r##"color="#7DB9E0""##];

/// The logo at a width, for the theme's background.
pub fn logo<'a>(t: &Theme, width: f32) -> Svg<'a> {
    let c = theme::of(t);
    let files = if width < 420.0 { SOLID } else { PLAN };
    Svg::new(Handle::from_memory(coloured(files, c.dark, c.accent).into_bytes())).width(width)
}

fn coloured(files: [&str; 2], dark: bool, accent: Color) -> String {
    let [r, g, b, _] = accent.into_rgba8();
    let i = usize::from(dark);
    files[i].replacen(DRAWN[i], &format!(r##"color="#{r:02x}{g:02x}{b:02x}""##), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_accent_goes_on_the_root_element() {
        for files in [PLAN, SOLID] {
            for dark in [false, true] {
                let svg = coloured(files, dark, Color::from_rgb8(0xb0, 0x35, 0x2b));
                let root = &svg[..svg.find('>').unwrap()];
                assert!(root.starts_with("<svg") && root.contains(r##" color="#b0352b""##), "{root}");
                assert!(svg.contains("currentColor"));
            }
        }
    }
}

//! Colours of engraved notation: `notes.color`, `#set noteheads(color: red)`,
//! `#notehead(color: blue)`.
//!
//! A colour is written as in Typst: a named colour (`red`, `navy`), `rgb("#c00")`,
//! `rgb(200, 0, 0)`, `rgb(80%, 0%, 0%)`, `luma(40%)`, or a hex string
//! (`"#cc0000"`). The engraver writes it into the SVG as `#rrggbb` (or
//! `#rrggbbaa` with an alpha).

/// Typst's named colours, with Typst's values.
pub const NAMED: &[(&str, &str)] = &[
    ("black", "#000000"),
    ("gray", "#aaaaaa"),
    ("silver", "#dddddd"),
    ("white", "#ffffff"),
    ("navy", "#001f3f"),
    ("blue", "#0074d9"),
    ("aqua", "#7fdbff"),
    ("teal", "#39cccc"),
    ("eastern", "#239dad"),
    ("purple", "#b10dc9"),
    ("fuchsia", "#f012be"),
    ("maroon", "#85144b"),
    ("red", "#ff4136"),
    ("orange", "#ff851b"),
    ("yellow", "#ffdc00"),
    ("olive", "#3d9970"),
    ("green", "#2ecc40"),
    ("lime", "#01ff70"),
];

/// True for the values that mean "no colour of its own": empty, `auto`, `none`.
pub fn is_unset(s: &str) -> bool {
    matches!(s.trim(), "" | "auto" | "none")
}

/// Read a colour as written (`red`, `rgb("#c00")`, `"#cc0000"`, `luma(50%)`)
/// into SVG form, `#rrggbb` or `#rrggbbaa`. `None` if it is not a colour.
pub fn parse(s: &str) -> Option<String> {
    let s = s.trim().trim_matches('"').trim();
    if let Some((_, hex)) = NAMED.iter().find(|(n, _)| *n == s) {
        return Some(hex.to_string());
    }
    if let Some(h) = s.strip_prefix('#') {
        return hex(h);
    }
    let (func, args) = s.split_once('(')?;
    let args = args.strip_suffix(')')?;
    let args: Vec<&str> = args.split(',').map(|a| a.trim()).filter(|a| !a.is_empty()).collect();
    match (func.trim(), args.as_slice()) {
        ("rgb", [one]) => hex(one.trim_matches('"').strip_prefix('#')?),
        ("rgb", [r, g, b]) => Some(format!("#{:02x}{:02x}{:02x}", channel(r)?, channel(g)?, channel(b)?)),
        ("rgb", [r, g, b, a]) => Some(format!("#{:02x}{:02x}{:02x}{:02x}", channel(r)?, channel(g)?, channel(b)?, channel(a)?)),
        ("luma", [l]) => {
            let l = channel(l)?;
            Some(format!("#{l:02x}{l:02x}{l:02x}"))
        }
        _ => None,
    }
}

/// `c00`, `cc0000`, `cc0000ff`: a hex colour, normalised to six or eight digits.
fn hex(h: &str) -> Option<String> {
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let h = h.to_ascii_lowercase();
    match h.len() {
        3 | 4 => Some(format!("#{}", h.chars().flat_map(|c| [c, c]).collect::<String>())),
        6 | 8 => Some(format!("#{h}")),
        _ => None,
    }
}

/// One channel: `0`–`255` or a percentage.
fn channel(s: &str) -> Option<u8> {
    if let Some(p) = s.strip_suffix('%') {
        let p: f64 = p.trim().parse().ok()?;
        return (0.0..=100.0).contains(&p).then(|| (p / 100.0 * 255.0).round() as u8);
    }
    let n: f64 = s.parse().ok()?;
    (0.0..=255.0).contains(&n).then(|| n.round() as u8)
}

/// What a colour setting takes, for error messages.
pub const EXPECTED: &str = "a colour, such as `red`, `navy`, `rgb(\"#c00\")`, `rgb(200, 0, 0)`, `luma(40%)` or `\"#cc0000\"`, or `auto` for the default";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read_as_in_typst() {
        assert_eq!(parse("red").as_deref(), Some("#ff4136"));
        assert_eq!(parse("rgb(\"#c00\")").as_deref(), Some("#cc0000"));
        assert_eq!(parse("\"#00ff00\"").as_deref(), Some("#00ff00"));
        assert_eq!(parse("rgb(255, 0, 0)").as_deref(), Some("#ff0000"));
        assert_eq!(parse("rgb(100%, 0%, 0%, 50%)").as_deref(), Some("#ff000080"));
        assert_eq!(parse("luma(0)").as_deref(), Some("#000000"));
        assert_eq!(parse("reddish"), None);
        assert_eq!(parse("rgb(300, 0, 0)"), None);
    }
}

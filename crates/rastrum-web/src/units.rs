//! Places in a text, in bytes as Rust counts and in UTF-16 units as JavaScript
//! does.

use serde_json::{json, Value};

use crate::Span;

/// The non-ASCII characters of a text, after which the two counts differ.
pub struct Units {
    /// The bytes and the units of each.
    wide: Vec<(Span, Span)>,
    len: usize,
}

impl Units {
    pub fn new(text: &str) -> Units {
        let (mut wide, mut extra) = (vec![], 0);
        for (i, c) in text.char_indices().filter(|(_, c)| !c.is_ascii()) {
            let unit = i - extra;
            wide.push((i..i + c.len_utf8(), unit..unit + c.len_utf16()));
            extra += c.len_utf8() - c.len_utf16();
        }
        Units { wide, len: text.len() }
    }

    /// The unit at a byte.
    pub fn unit(&self, byte: usize) -> usize {
        match self.wide.partition_point(|(b, _)| b.end <= byte).checked_sub(1) {
            Some(i) => self.wide[i].1.end + (byte - self.wide[i].0.end),
            None => byte,
        }
    }

    /// The byte at a unit: that after the character if the unit is inside one,
    /// and the end of the text if it is past it.
    pub fn byte(&self, unit: usize) -> usize {
        let next = self.wide.partition_point(|(_, u)| u.end <= unit);
        if let Some((b, u)) = self.wide.get(next).filter(|(_, u)| u.contains(&unit)) {
            return if unit == u.start { b.start } else { b.end };
        }
        let at = match next.checked_sub(1) {
            Some(i) => self.wide[i].0.end + (unit - self.wide[i].1.end),
            None => unit,
        };
        at.min(self.len)
    }

    pub fn range(&self, r: Span) -> Value {
        json!([self.unit(r.start), self.unit(r.end)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_and_units_agree_at_every_character() {
        for text in ["", "abc", "é♭𝄞x", "a é ♭♭ 𝄞𝄞 b"] {
            let u = Units::new(text);
            for i in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
                let unit = text[..i].encode_utf16().count();
                assert_eq!((u.unit(i), u.byte(unit)), (unit, i), "{text} at {i}");
            }
            assert_eq!(u.byte(99), text.len());
        }
        assert_eq!(Units::new("𝄞x").byte(1), 4);
    }
}

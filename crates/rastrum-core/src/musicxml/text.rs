//! Texts: Typst markup as runs of words, each italic, bold or neither, which
//! is as much of it as MusicXML's `<words>` says.

/// A stretch of text in one style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub italic: bool,
    pub bold: bool,
}

#[derive(Clone, Copy, Default)]
struct Look {
    italic: bool,
    bold: bool,
    /// Letters changed by `#upper` or `#lower`.
    case: Option<bool>,
}

/// The runs of a text, without the space around it. `italic` and `bold` are
/// how it is set as a whole.
pub fn runs(text: &str, markup: bool, italic: bool, bold: bool) -> Vec<Run> {
    let look = Look { italic, bold, case: None };
    let mut w = Writer { runs: vec![] };
    if markup {
        w.markup(&mut text.chars().peekable(), look);
    } else {
        w.push(text, look);
    }
    if let Some(r) = w.runs.first_mut() {
        r.text = r.text.trim_start().to_string();
    }
    if let Some(r) = w.runs.last_mut() {
        r.text = r.text.trim_end().to_string();
    }
    w.runs.retain(|r| !r.text.is_empty());
    w.runs
}

/// The text without its styles.
pub fn plain(text: &str, markup: bool) -> String {
    runs(text, markup, false, false).into_iter().map(|r| r.text).collect()
}

struct Writer {
    runs: Vec<Run>,
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

impl Writer {
    fn push(&mut self, text: &str, look: Look) {
        let text = match look.case {
            Some(true) => text.to_uppercase(),
            Some(false) => text.to_lowercase(),
            None => text.to_string(),
        };
        match self.runs.last_mut() {
            Some(r) if (r.italic, r.bold) == (look.italic, look.bold) => r.text.push_str(&text),
            _ => self.runs.push(Run { text, italic: look.italic, bold: look.bold }),
        }
    }

    /// A new line, without the space round it.
    fn line_break(&mut self, chars: &mut Chars) {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if let Some(r) = self.runs.last_mut() {
            r.text.truncate(r.text.trim_end().len());
            r.text.push('\n');
        }
    }

    /// Markup up to the bracket that closes it, or the end.
    fn markup(&mut self, chars: &mut Chars, mut look: Look) {
        while let Some(c) = chars.next() {
            match c {
                '\\' if chars.peek().is_none_or(|c| c.is_whitespace()) => self.line_break(chars),
                '\\' => {
                    if let Some(n) = chars.next() {
                        self.push(&n.to_string(), look);
                    }
                }
                '*' => look.bold = !look.bold,
                '_' => look.italic = !look.italic,
                '`' => {}
                '[' => self.markup(chars, look),
                ']' => return,
                '~' => self.push(" ", look),
                '#' if chars.peek() == Some(&'"') => {
                    chars.next();
                    let s = string(chars);
                    self.push(&s, look);
                }
                '#' if chars.peek().is_some_and(|c| c.is_ascii_alphabetic()) => self.code(chars, look),
                // Any white space is one space.
                c if c.is_whitespace() => {
                    if !self.runs.last().is_some_and(|r| r.text.ends_with([' ', '\n'])) {
                        self.push(" ", look);
                    }
                }
                c => self.push(&c.to_string(), look),
            }
        }
    }

    /// `#name`, `#name.field`, with any arguments and content blocks. A
    /// dynamic (`#p`) prints its letters.
    fn code(&mut self, chars: &mut Chars, mut look: Look) {
        let mut name = String::new();
        while let Some(&c) = chars.peek().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
            name.push(c);
            chars.next();
        }
        if crate::commands::DYNAMICS.contains(&name.as_str()) {
            self.push(&name, look);
            return;
        }
        while chars.peek() == Some(&'.') {
            let mut ahead = chars.clone();
            ahead.next();
            if !ahead.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                return;
            }
            chars.next();
            while chars.peek().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
                chars.next();
            }
        }
        match name.as_str() {
            "strong" => look.bold = true,
            "emph" => look.italic = true,
            "upper" => look.case = Some(true),
            "lower" => look.case = Some(false),
            _ => {}
        }
        if chars.peek() == Some(&'(') {
            chars.next();
            let prints = matches!(name.as_str(), "strong" | "emph" | "upper" | "lower" | "smallcaps" | "text" | "underline" | "overline" | "strike" | "highlight" | "super" | "sub" | "box");
            self.arguments(chars, &mut look, prints);
        }
        if name == "linebreak" {
            self.line_break(chars);
        }
        while chars.peek() == Some(&'[') {
            chars.next();
            self.markup(chars, look);
        }
    }

    /// Arguments up to the closing parenthesis. Those without a name are the
    /// text of the functions that print one.
    fn arguments(&mut self, chars: &mut Chars, look: &mut Look, prints: bool) {
        let (mut depth, mut name, mut word) = (0, String::new(), String::new());
        while let Some(c) = chars.next() {
            match c {
                ')' if depth == 0 => return,
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    name.clear();
                    word.clear();
                }
                ':' if depth == 0 => name = std::mem::take(&mut word),
                '"' => {
                    let s = string(chars);
                    match (name.as_str(), s.as_str()) {
                        ("", _) if prints && depth == 0 => self.push(&s, *look),
                        ("style", _) => look.italic = s != "normal",
                        ("weight", _) => look.bold = matches!(s.as_str(), "semibold" | "bold" | "extrabold" | "black"),
                        _ => {}
                    }
                }
                '[' if prints && depth == 0 && name.is_empty() => self.markup(chars, *look),
                '[' => Writer { runs: vec![] }.markup(chars, *look),
                c if c.is_whitespace() => {}
                c => word.push(c),
            }
        }
    }
}

/// The rest of a string, after its opening quote.
fn string(chars: &mut Chars) -> String {
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '"' => break,
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(markup: &str) -> String {
        let mark = |r: &Run| format!("{}{}{}", if r.italic { "/" } else { "" }, if r.bold { "!" } else { "" }, r.text);
        runs(markup, true, false, false).iter().map(mark).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn markup_is_runs_of_words() {
        assert_eq!(show(" dolce "), "dolce");
        assert_eq!(show("*Sw.* Gedackt 8'"), "!Sw.| Gedackt 8'");
        assert_eq!(show("_sub._ #p"), "/sub.| p");
        assert_eq!(show("#emph[molto *più*] mosso"), "/molto |/!più| mosso");
        assert_eq!(show(r"a \* b~c"), "a * b c");
    }

    #[test]
    fn functions_print_their_text() {
        assert_eq!(show("#upper(\"sul ponticello\")"), "SUL PONTICELLO");
        assert_eq!(show("#text(size: 0.6em)[quasi niente]"), "quasi niente");
        assert_eq!(show("#text(style: \"italic\", fill: rgb(\"#ff0000\"))[dolce]"), "/dolce");
        assert_eq!(show("#text(weight: \"bold\", \"solo\")"), "!solo");
        assert_eq!(show("#smallcaps[tutti] #h(1em)#sym.dots."), "tutti .");
        assert_eq!(show("#\"a_b\""), "a_b");
    }

    #[test]
    fn lines_break_where_they_are_told_to() {
        assert_eq!(show("#box[*Sw.* Oboe\n#linebreak()\n*Ped.* _Bourdon_\n]"), "!Sw.| Oboe\n|!Ped.| |/Bourdon");
        assert_eq!(show("a \\ b\n  c"), "a\nb c");
    }

    #[test]
    fn plain_texts_are_as_written() {
        assert_eq!(plain("* _a_ ", false), "* _a_");
        assert_eq!(runs("a", false, true, true), [Run { text: "a".into(), italic: true, bold: true }]);
    }
}

//! The code editor widget: line numbers, coloured text, the cursor and
//! selection, underlined problems and a scroll bar. It draws a [`Buffer`]
//! and turns keys and the mouse into [`Action`]s; the application changes
//! the buffer. Only the lines in sight are laid out, each once until it
//! changes.

use std::hash::{Hash, Hasher};
use std::ops::Range;

use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{tree, Id, Operation, Tree};
use iced::advanced::{layout, renderer, Clipboard, InputMethod, Layout, Renderer as _, Shell, Widget};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::time::{Duration, Instant};
use iced::{alignment, mouse, window, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector};
use rastrum_core::Severity;
use rastrum_ide::{Hint, HintKind};
use unicode_segmentation::UnicodeSegmentation;

use crate::buffer::{Buffer, Motion};
use crate::highlight::Highlighter;
use crate::theme;

type Paragraph = <Renderer as text::Renderer>::Paragraph;

/// What the user did in the editor.
#[derive(Clone, Debug)]
pub enum Action {
    Type(String),
    Newline,
    Backspace { word: bool },
    Delete { word: bool },
    Tab,
    BackTab,
    Go(Motion, bool),
    Place(usize, bool),
    Select(Range<usize>),
    /// A click with the command key held: go to the definition.
    Follow(usize),
    /// By this many pixels.
    Scroll(Vector),
    ScrollTo(f32),
    /// The size of the text area, when it changes.
    Resized(Size),
    /// The mouse rests on this place in the text (a point in the widget).
    Hover(Option<(usize, Point)>),
    Escape,
    /// Keys for the list of completions, when it is open.
    ListUp,
    ListDown,
    ListAccept,
    Focused,
    /// The mouse was pressed elsewhere.
    Blurred,
}

/// Something to underline.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub range: Range<usize>,
    pub severity: Severity,
}

/// The hints of a text, in order: what is shown in it but not written.
#[derive(Default)]
pub struct Hints(Vec<Hint>);

impl Hints {
    pub fn new(mut hints: Vec<Hint>) -> Hints {
        // What a note is said to be comes before the next one's bar number.
        hints.sort_by_key(|h| (h.offset, h.kind == HintKind::BarNumber));
        Hints(hints)
    }

    /// Those in a line, up to its end.
    fn of(&self, line: &Range<usize>) -> &[Hint] {
        let from = self.0.partition_point(|h| h.offset < line.start);
        let to = self.0.partition_point(|h| h.offset <= line.end);
        &self.0[from..to.max(from)]
    }

    /// How far the hints in a line push what is at `offset` to the right.
    pub fn push(&self, line: &Range<usize>, offset: usize, m: &Metrics) -> f32 {
        let chars: usize = self.of(line).iter().filter(|h| goes_before(h, offset)).map(|h| label(h).chars().count()).sum();
        chars as f32 * m.digit * SMALL
    }
}

/// Whether a hint is shown left of the cursor at `offset`: a bar number stands
/// before its note, and the others belong to the note they follow.
fn goes_before(h: &Hint, offset: usize) -> bool {
    h.offset < offset || h.offset == offset && h.kind == HintKind::BarNumber
}

fn label(h: &Hint) -> String {
    format!("{}{}{}", if h.pad_left { " " } else { "" }, h.label, if h.pad_right { " " } else { "" })
}

const BAR: f32 = 12.0;
/// The size of line numbers and hints beside the text's.
const SMALL: f32 = 0.88;
const BLINK: Duration = Duration::from_millis(530);
const REST: Duration = Duration::from_millis(450);

/// The measures of the text: font size, line height, the width of a digit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub font: Font,
    pub size: f32,
    pub line: f32,
    pub digit: f32,
}

impl Metrics {
    pub fn new(font: Font, size: f32) -> Metrics {
        let p = Paragraph::with_text(text_of("0000000000", font, size, size * 2.0));
        Metrics { font, size, line: (size * 1.5).round(), digit: p.min_width() / 10.0 }
    }

    /// The width of the line numbers of a text with so many lines.
    pub fn gutter(&self, lines: usize) -> f32 {
        (lines.to_string().len().max(3) as f32 * self.digit + 26.0).round()
    }
}

fn text_of<T>(content: T, font: Font, size: f32, line: f32) -> text::Text<T, Font> {
    text::Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::Absolute(Pixels(line)),
        font,
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    }
}

pub struct CodeEditor<'a, Message> {
    pub id: Id,
    pub buffer: &'a Buffer,
    pub highlighter: &'a Highlighter,
    pub marks: &'a [Mark],
    pub hints: &'a Hints,
    /// The colour of the hints.
    pub quiet: Color,
    pub found: &'a [Range<usize>],
    /// How far the text is scrolled, in pixels.
    pub scroll: Vector,
    pub metrics: Metrics,
    pub dark: bool,
    /// The list of completions is open: it gets the keys that work it.
    pub list_open: bool,
    /// Something lies over the window and gets the keys.
    pub covered: bool,
    pub on_action: Box<dyn Fn(Action) -> Message + 'a>,
}

struct Shaped {
    line: usize,
    key: u64,
    paragraph: Paragraph,
    shown: Shown,
}

/// A line with its hints in it.
#[derive(Debug, Default, PartialEq)]
struct Shown {
    text: String,
    /// Each hint: its place in the line as written, the stretch of `text` that
    /// is the hint, and whether the cursor at that place is after it.
    hints: Vec<(usize, Range<usize>, bool)>,
}

impl Shown {
    fn new(line: &str, start: usize, hints: &[Hint]) -> Shown {
        let mut s = Shown { text: String::with_capacity(line.len()), hints: vec![] };
        let mut done = 0;
        for h in hints {
            let at = h.offset - start;
            if !line.is_char_boundary(at) {
                continue;
            }
            s.text.push_str(&line[done..at]);
            let from = s.text.len();
            s.text.push_str(&label(h));
            s.hints.push((at, from..s.text.len(), goes_before(h, h.offset)));
            done = at;
        }
        s.text.push_str(&line[done..]);
        s
    }

    /// Where a byte of the line is in the text shown.
    fn at(&self, byte: usize) -> usize {
        byte + self.hints.iter().filter(|(at, _, after)| *at < byte || *at == byte && *after).map(|(_, r, _)| r.len()).sum::<usize>()
    }

    /// The byte of the line that a place in the text shown stands for; the
    /// place of the hint, inside one.
    fn written(&self, shown: usize) -> usize {
        let mut pushed = 0;
        for (at, r, _) in &self.hints {
            if shown < r.start {
                break;
            }
            if shown < r.end {
                return *at;
            }
            pushed += r.len();
        }
        shown - pushed
    }
}

#[derive(Default)]
struct State {
    focused: bool,
    window_unfocused: bool,
    since: Option<Instant>,
    now: Option<Instant>,
    lines: Vec<Shaped>,
    drag: Option<Drag>,
    click: Option<iced::advanced::mouse::Click>,
    modifiers: Modifiers,
    size: Size,
    /// Where the mouse is, since when, and whether that was reported.
    rest: Option<(Point, Instant, bool)>,
}

enum Drag {
    Characters,
    Words(Range<usize>),
    Lines(Range<usize>),
    /// The scroll bar, held this far below the top of its thumb.
    Bar(f32),
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
        self.since = Some(Instant::now());
    }
    fn unfocus(&mut self) {
        self.focused = false;
    }
}

/// How far into a line a byte of it is drawn.
fn x_of(s: &Shaped, byte: usize) -> f32 {
    x_shown(s, s.shown.at(byte))
}

fn x_shown(Shaped { paragraph: p, shown: Shown { text: line, .. }, .. }: &Shaped, byte: usize) -> f32 {
    if byte == 0 {
        return 0.0;
    }
    p.grapheme_position(0, line[..byte].graphemes(false).count()).map_or(0.0, |p| p.x)
}

impl<'a, Message> CodeEditor<'a, Message> {
    fn gutter(&self) -> f32 {
        self.metrics.gutter(self.buffer.line_count())
    }

    fn text_area(&self, bounds: Rectangle) -> Rectangle {
        let g = self.gutter();
        Rectangle { x: bounds.x + g, width: (bounds.width - g).max(0.0), ..bounds }
    }

    fn visible(&self, height: f32) -> Range<usize> {
        let first = (self.scroll.y / self.metrics.line).floor().max(0.0) as usize;
        let last = ((self.scroll.y + height) / self.metrics.line).ceil() as usize;
        first.min(self.buffer.line_count())..last.min(self.buffer.line_count())
    }

    fn content_height(&self, height: f32) -> f32 {
        content_height(self.buffer.line_count(), self.metrics.line, height)
    }

    fn thumb(&self, bounds: Rectangle) -> Option<Rectangle> {
        let content = self.content_height(bounds.height);
        if content <= bounds.height + 0.5 {
            return None;
        }
        let h = (bounds.height * bounds.height / content).max(28.0);
        let y = self.scroll.y / (content - bounds.height) * (bounds.height - h);
        Some(Rectangle { x: bounds.x + bounds.width - BAR, y: bounds.y + y, width: BAR, height: h })
    }

    fn hit(&self, state: &State, bounds: Rectangle, at: Point) -> usize {
        let y = (at.y - bounds.y + self.scroll.y) / self.metrics.line;
        if y < 0.0 {
            return 0;
        }
        let line = (y as usize).min(self.buffer.line_count() - 1);
        let r = self.buffer.line_range(line);
        let x = (at.x - bounds.x - self.gutter() + self.scroll.x).max(0.0);
        let text = &self.buffer.text()[r.clone()];
        let make;
        let s = match state.lines.iter().find(|l| l.line == line) {
            Some(l) => l,
            None => {
                make = self.shape(line, &mut vec![]);
                &make
            }
        };
        let shown = s.paragraph.hit_test(Point::new(x, self.metrics.line / 2.0)).map_or(0, |h| h.cursor());
        let mut byte = s.shown.written(shown).min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        r.start + byte
    }

    /// Lay a line out, or take it from the lines laid out before.
    fn shape(&self, line: usize, old: &mut Vec<Shaped>) -> Shaped {
        let (text, r) = (self.buffer.line(line), self.buffer.line_range(line));
        let tokens = self.highlighter.tokens(line);
        let shown = Shown::new(text, r.start, self.hints.of(&r));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (text, tokens, &shown.text, self.metrics.size.to_bits(), self.metrics.font, self.dark).hash(&mut h);
        shown.hints.hash(&mut h);
        let key = h.finish();
        let paragraph = match old.iter().position(|s| s.key == key) {
            Some(i) => old.swap_remove(i).paragraph,
            None => Paragraph::with_spans::<()>(text_of(&self.spans(text, tokens, &shown)[..], self.metrics.font, self.metrics.size, self.metrics.line)),
        };
        Shaped { line, key, paragraph, shown }
    }

    fn spans<'t>(&self, text: &'t str, tokens: &[(Range<usize>, crate::highlight::Ink)], shown: &'t Shown) -> Vec<text::Span<'t, (), Font>> {
        let hint = |r: &Range<usize>| text::Span::new(&shown.text[r.clone()]).size(self.metrics.size * SMALL).color(self.quiet);
        let whole = [(0..text.len(), None)];
        let tokens: Vec<_> = if tokens.is_empty() { whole.into() } else { tokens.iter().map(|(r, ink)| (r.clone(), Some(ink.color(self.dark)))).collect() };
        let mut hints = shown.hints.iter().peekable();
        let mut out = vec![];
        for (r, color) in tokens {
            let mut from = r.start;
            while let Some((at, h, _)) = hints.next_if(|(at, ..)| *at < r.end) {
                if from < *at {
                    out.push(text::Span::new(&text[from..*at]).color_maybe(color));
                    from = *at;
                }
                out.push(hint(h));
            }
            out.push(text::Span::new(&text[from..r.end]).color_maybe(color));
        }
        out.extend(hints.map(|(_, h, _)| hint(h)));
        out
    }

    fn key(&self, key: &Key, m: Modifiers, text: Option<&str>) -> Option<Action> {
        let word = m.jump();
        if let Key::Named(n) = key {
            if self.list_open {
                match n {
                    Named::ArrowUp => return Some(Action::ListUp),
                    Named::ArrowDown => return Some(Action::ListDown),
                    Named::Enter | Named::Tab if !m.shift() => return Some(Action::ListAccept),
                    _ => {}
                }
            }
            let go = |motion| Some(Action::Go(motion, m.shift()));
            return match n {
                Named::ArrowLeft if m.macos_command() => go(Motion::Home),
                Named::ArrowRight if m.macos_command() => go(Motion::End),
                Named::ArrowUp if m.macos_command() => go(Motion::Start),
                Named::ArrowDown if m.macos_command() => go(Motion::Finish),
                Named::ArrowLeft => go(if word { Motion::WordLeft } else { Motion::Left }),
                Named::ArrowRight => go(if word { Motion::WordRight } else { Motion::Right }),
                Named::ArrowUp if !m.command() && !m.alt() => go(Motion::Up(1)),
                Named::ArrowDown if !m.command() && !m.alt() => go(Motion::Down(1)),
                Named::Home => go(if m.command() { Motion::Start } else { Motion::Home }),
                Named::End => go(if m.command() { Motion::Finish } else { Motion::End }),
                // The application knows how tall a page is.
                Named::PageUp if !m.command() => go(Motion::Up(0)),
                Named::PageDown if !m.command() => go(Motion::Down(0)),
                Named::Enter if !m.command() => Some(Action::Newline),
                Named::Backspace => Some(Action::Backspace { word }),
                Named::Delete => Some(Action::Delete { word }),
                Named::Tab if m.command() || m.control() => None,
                Named::Tab if m.shift() => Some(Action::BackTab),
                Named::Tab => Some(Action::Tab),
                Named::Escape => Some(Action::Escape),
                Named::Space if !m.command() && !m.control() => Some(Action::Type(" ".into())),
                _ => None,
            };
        }
        // AltGr arrives as Ctrl+Alt on Windows, with the character it types.
        if (m.control() || m.logo()) && !(m.control() && m.alt()) {
            return None;
        }
        text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)).map(|t| Action::Type(t.to_string()))
    }
}

/// The height the text scrolls over: the last line can go near the top.
pub fn content_height(lines: usize, line: f32, view: f32) -> f32 {
    lines as f32 * line + (view - 4.0 * line).max(0.0) * if lines as f32 * line > view { 1.0 } else { 0.0 }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for CodeEditor<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        let state = tree.state.downcast_mut::<State>();
        let mut old = std::mem::take(&mut state.lines);
        for line in self.visible(size.height) {
            let shaped = self.shape(line, &mut old);
            state.lines.push(shaped);
        }
        layout::Node::new(size)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, _renderer: &Renderer, operation: &mut dyn Operation) {
        operation.focusable(Some(&self.id), layout.bounds(), tree.state.downcast_mut::<State>());
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let on = &self.on_action;
        let area = Size::new(self.text_area(bounds).width, bounds.height);
        if state.size != area {
            state.size = area;
            shell.publish(on(Action::Resized(area)));
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_over(bounds) else {
                    if std::mem::take(&mut state.focused) {
                        shell.publish(on(Action::Blurred));
                    }
                    return;
                };
                state.focus();
                shell.publish(on(Action::Focused));
                shell.capture_event();
                state.rest = None;
                if at.x >= bounds.x + bounds.width - BAR {
                    if let Some(t) = self.thumb(bounds) {
                        let grip = if t.contains(at) { at.y - t.y } else { t.height / 2.0 };
                        state.drag = Some(Drag::Bar(grip));
                        self.drag_bar(bounds, at, grip, shell);
                        return;
                    }
                }
                let offset = self.hit(state, bounds, at);
                if state.modifiers.command() && !state.modifiers.shift() {
                    shell.publish(on(Action::Follow(offset)));
                    return;
                }
                let click = iced::advanced::mouse::Click::new(at, mouse::Button::Left, state.click);
                state.click = Some(click);
                let gutter = at.x < bounds.x + self.gutter();
                match click.kind() {
                    _ if state.modifiers.shift() => {
                        state.drag = Some(Drag::Characters);
                        shell.publish(on(Action::Place(offset, true)));
                    }
                    iced::advanced::mouse::click::Kind::Single if !gutter => {
                        state.drag = Some(Drag::Characters);
                        shell.publish(on(Action::Place(offset, false)));
                    }
                    iced::advanced::mouse::click::Kind::Double if !gutter => {
                        let w = self.buffer.word_at(offset);
                        state.drag = Some(Drag::Words(w.clone()));
                        shell.publish(on(Action::Select(w)));
                    }
                    _ => {
                        let l = self.buffer.whole_line_at(offset);
                        state.drag = Some(Drag::Lines(l.clone()));
                        shell.publish(on(Action::Select(l)));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => state.drag = None,
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let at = *position;
                match &state.drag {
                    Some(Drag::Bar(grip)) => self.drag_bar(bounds, at, *grip, shell),
                    Some(drag) => {
                        let offset = self.hit(state, bounds, at);
                        let extend = |from: &Range<usize>, to: Range<usize>| if to.start < from.start { from.end..to.start } else { from.start..to.end.max(from.end) };
                        shell.publish(on(match drag {
                            Drag::Words(w) => Action::Select(extend(w, self.buffer.word_at(offset))),
                            Drag::Lines(l) => Action::Select(extend(l, self.buffer.whole_line_at(offset))),
                            _ => Action::Place(offset, true),
                        }));
                    }
                    None => {
                        let inside = self.text_area(bounds);
                        let over = cursor.is_over(inside) && at.x < bounds.x + bounds.width - BAR;
                        if state.rest.is_some_and(|(p, _, told)| told && p.distance(at) > 6.0) {
                            shell.publish(on(Action::Hover(None)));
                            state.rest = None;
                        }
                        if !over {
                            state.rest = None;
                        } else if state.rest.is_none_or(|(p, _, told)| !told && p != at) {
                            state.rest = Some((at, Instant::now(), false));
                            shell.request_redraw_at(Instant::now() + REST);
                        }
                    }
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let (x, y) = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * self.metrics.digit * 6.0, y * self.metrics.line * 3.0),
                    mouse::ScrollDelta::Pixels { x, y } => (x, y),
                };
                let by = if state.modifiers.shift() && x == 0.0 { Vector::new(-y, 0.0) } else { Vector::new(-x, -y) };
                if !state.modifiers.command() {
                    shell.publish(on(Action::Scroll(by)));
                    shell.capture_event();
                }
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => state.modifiers = *m,
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, text, .. }) if state.focused && !self.covered => {
                if let Some(a) = self.key(key, *modifiers, text.as_deref()) {
                    // Escape also closes what the application has open.
                    state.since = Some(Instant::now());
                    state.rest = None;
                    shell.publish(on(a));
                    shell.capture_event();
                }
            }
            Event::InputMethod(iced::advanced::input_method::Event::Commit(text)) if state.focused && !self.covered => {
                shell.publish(on(Action::Type(text.clone())));
                shell.capture_event();
            }
            Event::Window(window::Event::Unfocused) => state.window_unfocused = true,
            Event::Window(window::Event::Focused) => {
                state.window_unfocused = false;
                state.since = Some(Instant::now());
                shell.request_redraw();
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = Some(*now);
                if let Some((at, since, false)) = state.rest {
                    if *now >= since + REST {
                        state.rest = Some((at, since, true));
                        let y = (at.y - bounds.y + self.scroll.y) / self.metrics.line;
                        let offset = (y >= 0.0 && (y as usize) < self.buffer.line_count()).then(|| self.hit(state, bounds, at));
                        shell.publish(on(Action::Hover(offset.map(|o| (o, at - Vector::new(bounds.x, bounds.y))))));
                    } else {
                        shell.request_redraw_at(since + REST);
                    }
                }
                if state.focused && !state.window_unfocused {
                    let since = state.since.unwrap_or(*now);
                    let step = now.saturating_duration_since(since).as_millis() / BLINK.as_millis();
                    shell.request_redraw_at(since + BLINK * (step as u32 + 1));
                    shell.request_input_method::<&str>(&InputMethod::Enabled {
                        cursor: self.caret(state, bounds).unwrap_or(Rectangle::new(bounds.position(), Size::new(1.0, self.metrics.line))),
                        purpose: iced::advanced::input_method::Purpose::Normal,
                        preedit: None,
                    });
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        let bounds = layout.bounds();
        match cursor.position_over(bounds) {
            Some(p) if p.x >= bounds.x + bounds.width - BAR && self.thumb(bounds).is_some() => mouse::Interaction::Idle,
            Some(p) if p.x < bounds.x + self.gutter() => mouse::Interaction::Idle,
            Some(_) if tree.state.downcast_ref::<State>().modifiers.command() => mouse::Interaction::Pointer,
            Some(_) => mouse::Interaction::Text,
            None => mouse::Interaction::None,
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let c = theme::of(theme);
        let m = &self.metrics;
        let area = self.text_area(bounds);
        let quad = |r: &mut Renderer, bounds: Rectangle, color: Color, radius: f32| {
            r.fill_quad(renderer::Quad { bounds, border: iced::border::rounded(radius), ..Default::default() }, color);
        };
        let sel = self.buffer.selection();
        let current = self.buffer.line_of(self.buffer.cursor());
        renderer.with_layer(clip, |r| {
            quad(r, bounds, c.back, 0.0);
            // What is behind the text is drawn first, clipped to its area.
            for s in &state.lines {
                let y = bounds.y + s.line as f32 * m.line - self.scroll.y;
                let line = self.buffer.line_range(s.line);
                let left = area.x - self.scroll.x;
                if s.line == current && sel.is_empty() {
                    quad(r, Rectangle { y, height: m.line, ..bounds }, c.current_line, 0.0);
                }
                let stretch = |range: &Range<usize>, past_end: f32| -> Option<Rectangle> {
                    if range.start > line.end || range.end < line.start {
                        return None;
                    }
                    let x0 = left + x_of(s, range.start.max(line.start) - line.start);
                    let mut x1 = left + x_of(s, range.end.min(line.end) - line.start);
                    if range.end > line.end {
                        x1 += past_end;
                    }
                    Rectangle { x: x0, y, width: (x1 - x0).max(0.0), height: m.line }.intersection(&area)
                };
                for (_, h, _) in &s.shown.hints {
                    let label = &s.shown.text[h.clone()];
                    let (from, to) = (h.end - label.trim_start().len(), h.start + label.trim_end().len());
                    let (x0, x1) = (x_shown(s, from), x_shown(s, to.max(from)));
                    let tint = Rectangle { x: left + x0 - 1.0, y: y + 3.0, width: x1 - x0 + 2.0, height: m.line - 6.0 };
                    if let Some(b) = tint.intersection(&area) {
                        quad(r, b, self.quiet.scale_alpha(0.13), 3.0);
                    }
                }
                if !sel.is_empty() {
                    if let Some(b) = stretch(&sel, m.digit * 0.6) {
                        quad(r, b, c.selection, 0.0);
                    }
                }
                for f in self.found.iter().filter(|f| **f != sel) {
                    if let Some(b) = stretch(f, 0.0) {
                        quad(r, b, c.found, 2.0);
                    }
                }
                let mut worst: Option<Severity> = None;
                for mark in self.marks {
                    let mut range = mark.range.clone();
                    if range.start > line.end || range.end < line.start || (range.end == line.start && !range.is_empty()) {
                        continue;
                    }
                    if self.buffer.line_of(range.start) == s.line {
                        let more = |a: Severity, b: Severity| if (a as u8) < (b as u8) { a } else { b };
                        worst = Some(worst.map_or(mark.severity, |w| more(w, mark.severity)));
                    }
                    if range.is_empty() {
                        range.end += 1;
                    }
                    if let Some(b) = stretch(&range, m.digit) {
                        // A wave, in steps two pixels long.
                        let color = c.severity(mark.severity);
                        let end = b.x + b.width.max(m.digit * 0.8);
                        let (mut x, mut up) = (b.x, false);
                        while x < end {
                            quad(r, Rectangle { x, y: y + m.line - if up { 4.0 } else { 3.0 }, width: 2.0f32.min(end - x), height: 1.0 }, color, 0.0);
                            x += 2.0;
                            up = !up;
                        }
                    }
                }
                if let Some(w) = worst {
                    quad(r, Rectangle { x: bounds.x + 6.0, y: y + m.line / 2.0 - 3.0, width: 6.0, height: 6.0 }, c.severity(w), 3.0);
                }
            }
            if let Some(caret) = self.caret(state, bounds).filter(|_| self.caret_shown(state)) {
                if let Some(b) = caret.intersection(&area) {
                    quad(r, b, c.text, 0.0);
                }
            }
            // The software renderer cuts such a text only where its clip reaches
            // past the layer, which cuts it in any case.
            let past = clip.expand(1.0);
            for s in &state.lines {
                let y = bounds.y + s.line as f32 * m.line - self.scroll.y;
                let digits = (s.line + 1).to_string();
                let x = area.x - 12.0 - digits.len() as f32 * m.digit * SMALL;
                // Text of no bounded size is cut off after its first letter.
                let number = text::Text { bounds: Size::new(200.0, m.line), size: Pixels(m.size * SMALL), ..text_of(digits, m.font, m.size, m.line) };
                r.fill_text(number, Point::new(x, y), if s.line == current { c.text } else { c.muted.scale_alpha(0.75) }, past);
                if let Some(clip) = area.intersection(&clip) {
                    r.fill_paragraph(&s.paragraph, Point::new(area.x - self.scroll.x, y), c.text, clip);
                }
            }
        });
        if let Some(t) = self.thumb(bounds) {
            renderer.with_layer(clip, |r| {
                let content = self.content_height(bounds.height);
                for mark in self.marks {
                    let y = self.buffer.line_of(mark.range.start.min(self.buffer.text().len())) as f32 * m.line / content * bounds.height;
                    quad(r, Rectangle { x: t.x + 3.0, y: bounds.y + y, width: BAR - 4.0, height: 2.0 }, c.severity(mark.severity), 0.0);
                }
                quad(r, Rectangle { x: t.x + 3.0, width: BAR - 6.0, ..t }, c.muted.scale_alpha(if matches!(state.drag, Some(Drag::Bar(_))) { 0.7 } else { 0.35 }), 3.0);
            });
        }
    }
}

impl<'a, Message> CodeEditor<'a, Message> {
    fn drag_bar(&self, bounds: Rectangle, at: Point, grip: f32, shell: &mut Shell<'_, Message>) {
        if let Some(t) = self.thumb(bounds) {
            let room = (bounds.height - t.height).max(1.0);
            let part = ((at.y - grip - bounds.y) / room).clamp(0.0, 1.0);
            shell.publish((self.on_action)(Action::ScrollTo(part * (self.content_height(bounds.height) - bounds.height))));
        }
    }

    fn caret_shown(&self, state: &State) -> bool {
        if self.covered {
            return false;
        }
        let (Some(now), Some(since)) = (state.now, state.since) else { return state.focused };
        state.focused && !state.window_unfocused && (now.saturating_duration_since(since).as_millis() / BLINK.as_millis()) % 2 == 0
    }

    fn caret(&self, state: &State, bounds: Rectangle) -> Option<Rectangle> {
        let cursor = self.buffer.cursor();
        let line = self.buffer.line_of(cursor);
        let s = state.lines.iter().find(|l| l.line == line)?;
        let r = self.buffer.line_range(line);
        let x = x_of(s, cursor - r.start);
        let y = bounds.y + line as f32 * self.metrics.line - self.scroll.y;
        Some(Rectangle { x: (bounds.x + self.gutter() + x - self.scroll.x).round(), y: y + 2.0, width: 2.0, height: self.metrics.line - 4.0 })
    }
}

impl<'a, Message: 'a> From<CodeEditor<'a, Message>> for Element<'a, Message, Theme, Renderer> {
    fn from(e: CodeEditor<'a, Message>) -> Self {
        Element::new(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hint(offset: usize, label: &str, kind: HintKind) -> Hint {
        let pad = kind != HintKind::Duration;
        Hint { offset, label: label.into(), kind, tooltip: String::new(), pad_left: kind == HintKind::Pitch, pad_right: pad }
    }

    #[test]
    fn hints_are_shown_but_not_written() {
        // The second line of a text; the first is three bytes long.
        let line = "é4 d e";
        let hints = Hints::new(vec![hint(4, "m.1", HintKind::BarNumber), hint(9, "D4", HintKind::Pitch), hint(9, "4", HintKind::Duration), hint(11, "E4", HintKind::Pitch), hint(20, "m.9", HintKind::BarNumber)]);
        let s = Shown::new(line, 4, hints.of(&(4..11)));
        assert_eq!(s.text, "m.1 é4 d D4 4 e E4 ");
        // The cursor goes after a bar number, and right after a note.
        assert_eq!([0, 2, 4, 5, 6, 7].map(|b| s.at(b)), [4, 6, 8, 9, 15, 16]);
        for b in [0, 2, 3, 4, 5, 6, 7] {
            assert_eq!(s.written(s.at(b)), b, "{b}");
        }
        // A click on a hint goes to its place, and one after the end to the end.
        assert_eq!([0, 2, 10, 13, 17, s.text.len()].map(|b| s.written(b)), [0, 0, 5, 5, 7, 7]);
        // Without hints, a line is what it is.
        let plain = Shown::new(line, 4, &[]);
        assert_eq!((plain.text.as_str(), plain.at(3), plain.written(3)), (line, 3, 3));
    }
}

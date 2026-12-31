//! What the window looks like.

mod wizard;

use std::path::Path;

use iced::widget::{button, checkbox, column, container, markdown, mouse_area, opaque, pane_grid, pick_list, pin, radio, row, rule, scrollable, sensor, space, stack, text, text_editor, text_input, tooltip};
use iced::overlay::menu;
use iced::{alignment, font, padding, Background, Border, Element, Font, Length, Padding, Point, Theme, Vector};
use rastrum_cli::session::View;
use rastrum_core::Severity;
use rastrum_install::exec::Outcome;
use rastrum_install::fonts;
use rastrum_install::plan::TypstSource;

use crate::app::{After, App, Dialog, Doc, PopUp, Message, Preview, Slot, Zoom, EDITOR, FIELD, FIND};
use crate::code::CodeEditor;
use crate::logo::logo;
use crate::menu::{menus, Command, Entry, Hints, Layout};
use crate::native;
use crate::pages::Pages;
use crate::report::{self, Report};
use crate::settings::AutoSave;
use crate::setup::{self, SetUp, Status};
use crate::theme::{self, Accent, Choice, Colors};

/// The interface's font. It comes with the editor.
pub const UI: Font = Font { family: font::Family::Name("Noto Sans"), ..Font::DEFAULT };
const BOLD: Font = Font { weight: font::Weight::Semibold, ..UI };
/// Has the arrows and dots the other does not.
const SIGNS: Font = Font { family: font::Family::Name("Noto Sans Mono"), ..Font::DEFAULT };

const BAR: f32 = 30.0;
/// The height of a completion.
pub const LIST_ROW: f32 = 24.0;

type El<'a> = Element<'a, Message>;

// ── Styles ──────────────────────────────────────────────────────────────

fn panel(t: &Theme) -> container::Style {
    let c = theme::of(t);
    container::Style { background: Some(c.back.into()), text_color: Some(c.text), ..Default::default() }
}

fn raised(t: &Theme) -> container::Style {
    let c = theme::of(t);
    container::Style {
        background: Some(c.raised.into()),
        text_color: Some(c.text),
        // No shadow: where iced draws without a graphics card, shadows darken
        // with each redraw.
        border: Border { color: c.edge, width: 1.0, radius: 6.0.into() },
        ..Default::default()
    }
}

fn filled(pick: fn(&Colors) -> iced::Color) -> impl Fn(&Theme) -> container::Style {
    move |t| container::Style { background: Some(pick(&theme::of(t)).into()), ..Default::default() }
}

/// A button that is only text until the mouse is on it.
fn flat(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, s| {
        let c = theme::of(t);
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (on || hover).then_some(Background::Color(c.hover)),
            text_color: if s == button::Status::Disabled { c.muted.scale_alpha(0.6) } else { c.text },
            border: Border { radius: 4.0.into(), ..Default::default() },
            ..Default::default()
        }
    }
}

fn plain(t: &Theme, s: button::Status) -> button::Style {
    let c = theme::of(t);
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(if hover { c.hover } else { c.raised }.into()),
        text_color: if s == button::Status::Disabled { c.muted } else { c.text },
        border: Border { color: c.border, width: 1.0, radius: 5.0.into() },
        ..Default::default()
    }
}

fn primary(t: &Theme, s: button::Status) -> button::Style {
    let c = theme::of(t);
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    if s == button::Status::Disabled {
        return button::Style { text_color: c.muted.scale_alpha(0.6), ..plain(t, s) };
    }
    button::Style {
        background: Some(if hover { c.accent.scale_alpha(0.85) } else { c.accent }.into()),
        text_color: if c.dark { c.back } else { iced::Color::WHITE },
        border: Border { radius: 5.0.into(), ..Default::default() },
        ..Default::default()
    }
}

fn muted(t: &Theme) -> text::Style {
    text::Style { color: Some(theme::of(t).muted) }
}

fn coloured(pick: fn(&Colors) -> iced::Color) -> impl Fn(&Theme) -> text::Style {
    move |t| text::Style { color: Some(pick(&theme::of(t))) }
}

fn severity(s: Severity) -> impl Fn(&Theme) -> text::Style {
    move |t| text::Style { color: Some(theme::of(t).severity(s)) }
}

fn line(t: &Theme) -> rule::Style {
    rule::Style { color: theme::of(t).border, radius: 0.0.into(), fill_mode: rule::FillMode::Full, snap: true }
}

fn across<'a>() -> El<'a> {
    rule::horizontal(1).style(line).into()
}

fn sign<'a>(s: &'a str) -> text::Text<'a> {
    text(s).font(SIGNS)
}

fn action<'a>(label: &'a str, m: Message) -> button::Button<'a, Message> {
    button(text(label)).padding([5, 12]).style(plain).on_press(m)
}

// ── The window ──────────────────────────────────────────────────────────

pub fn view(app: &App) -> El<'_> {
    let grid = pane_grid(&app.grid, |_, slot, _| {
        pane_grid::Content::new(match slot {
            Slot::Explorer => explorer(app),
            Slot::Code => code(app),
            Slot::Preview(id) => app.previews.iter().find(|p| p.id == *id).map_or_else(|| space().into(), |p| preview(app, p)),
        })
    })
    .spacing(5)
    .min_size(130)
    .on_resize(6, Message::Resize)
    .style(|t: &Theme| {
        let c = theme::of(t);
        let split = pane_grid::Line { color: c.accent, width: 2.0 };
        pane_grid::Style { hovered_region: pane_grid::Highlight { background: c.selection.into(), border: Border::default() }, picked_split: split, hovered_split: split }
    });
    let mut all = column![];
    if !native::NATIVE {
        all = all.push(menu_bar(app)).push(across());
    }
    all = all.push(container(grid).height(Length::Fill).style(filled(|c| c.border)));
    if app.settings.problems {
        all = all.push(across()).push(problems(app));
    }
    all = all.push(across()).push(status(app));
    let base = container(all).width(Length::Fill).height(Length::Fill).style(panel);
    let top = if native::NATIVE { 0.0 } else { BAR + 1.0 };
    let over: Option<El> = if let Some(d) = &app.dialog {
        let shade = |_: &Theme| container::Style { background: Some(iced::Color::BLACK.scale_alpha(0.35).into()), ..Default::default() };
        Some(opaque(container(container(dialog(app, d)).style(raised).padding(20)).center(Length::Fill).padding(24).style(shade)))
    } else if let (Some(i), false) = (app.menu, native::NATIVE) {
        // A click anywhere below the menu bar closes the menu.
        let away = opaque(mouse_area(space().width(Length::Fill).height(Length::Fill)).on_press(Message::MenuOpen(None)).on_right_press(Message::MenuOpen(None)));
        Some(column![space().height(top), stack![away, pin(opaque(dropdown(app, i))).x(menu_x(i)).y(0)]].into())
    } else if let Some((what, at)) = &app.popped {
        let away = opaque(mouse_area(space().width(Length::Fill).height(Length::Fill)).on_press(Message::ClosePopUp).on_right_press(Message::ClosePopUp));
        let (menu, at) = match what {
            PopUp::Row(path) => (row_menu(path), Point::new(at.x, at.y - top)),
            // Under the button, and inside the window.
            PopUp::Export(view) => (export_menu(app, view), Point::new((at.x - 30.0).min(app.settings.window.0 - EXPORT - 8.0).max(0.0), at.y + 14.0 - top)),
        };
        Some(column![space().height(top), stack![away, pin(opaque(menu)).position(at)]].into())
    } else {
        None
    };
    // The same tree with and without something over it, or the code would
    // lose its place.
    stack![base, over.unwrap_or_else(|| space().into())].into()
}

/// The width of a menu's title, set by hand so that its list can go below.
fn menu_width(title: &str) -> f32 {
    title.len() as f32 * 7.5 + 20.0
}

fn menu_x(i: usize) -> f32 {
    4.0 + menus().iter().take(i).map(|m| menu_width(m.title)).sum::<f32>()
}

fn menu_bar(app: &App) -> El<'_> {
    let titles = menus().into_iter().enumerate().map(|(i, m)| {
        let b = button(text(m.title).center()).width(menu_width(m.title)).height(24).padding([2, 0]).style(flat(app.menu == Some(i))).on_press(Message::MenuOpen(Some(i)));
        mouse_area(b).on_enter(Message::MenuEnter(i)).into()
    });
    container(row(titles)).padding([3, 4]).width(Length::Fill).height(BAR).into()
}

fn dropdown(app: &App, i: usize) -> El<'_> {
    let Some(menu) = menus().into_iter().nth(i) else { return space().into() };
    let entries = menu.entries.into_iter().map(|e| match e {
        Entry::Line => container(across()).padding([4, 8]).into(),
        Entry::Item(c, label, key) => {
            let (enabled, checked) = app.state(c);
            let mark = if checked == Some(true) { "●" } else { "" };
            let keys = text(key.map(|k| k.show()).unwrap_or_default()).size(12).style(muted);
            let inner = row![container(sign(mark).size(8)).width(18).center_y(18), text(label), space().width(Length::Fill), keys].align_y(alignment::Vertical::Center);
            button(inner).width(Length::Fill).padding(Padding { top: 3.0, bottom: 3.0, left: 6.0, right: 12.0 }).style(flat(false)).on_press_maybe(enabled.then_some(Message::Run(c))).into()
        }
    });
    container(column(entries)).width(310).padding(5).style(raised).into()
}

// ── The explorer ────────────────────────────────────────────────────────

fn explorer(app: &App) -> El<'_> {
    let e = &app.explorer;
    let Some(root) = &e.root else {
        let empty = column![text("No folder is open.").style(muted), action("Open Folder…", Message::Run(Command::OpenFolder))].spacing(10);
        return container(empty).padding(14).width(Length::Fill).height(Length::Fill).style(panel).into();
    };
    let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| root.display().to_string());
    let head = row![
        text(name).font(BOLD).width(Length::Fill).wrapping(text::Wrapping::None),
        tip(button(sign("+")).padding([1, 6]).style(flat(false)).on_press(Message::NewIn(root.clone(), false)), "New file"),
    ]
    .align_y(alignment::Vertical::Center);
    let active = app.doc().map(|d| &d.path);
    let rows = e.rows.iter().map(|r| {
        let mark = if !r.folder { "" } else if r.open { "▾" } else { "▸" };
        let score = r.path.extension().is_some_and(|e| e == "ras" || e == "typ") || r.folder || r.name == "rastrum.toml";
        let name = text(&r.name).wrapping(text::Wrapping::None);
        let label = row![container(sign(mark).size(12)).width(16), if score { name } else { name.style(muted) }].align_y(alignment::Vertical::Center);
        let b = button(label).width(Length::Fill).padding(Padding { top: 2.0, bottom: 2.0, left: 4.0 + 14.0 * r.depth as f32, right: 4.0 }).style(flat(active == Some(&r.path))).on_press(Message::Row(r.path.clone(), r.folder));
        mouse_area(b).on_right_press(Message::PopUp(PopUp::Row(r.path.clone()))).into()
    });
    let list = scrolling(column(rows).width(Length::Fill).padding(padding::right(8))).height(Length::Fill).direction(thin());
    let all = column![container(head).padding(Padding { top: 6.0, bottom: 4.0, left: 10.0, right: 6.0 }), list];
    container(all).width(Length::Fill).height(Length::Fill).clip(true).style(panel).into()
}

fn scrolling<'a>(e: impl Into<El<'a>>) -> scrollable::Scrollable<'a, Message> {
    scrollable(e).style(|t: &Theme, s| {
        let c = theme::of(t);
        let default = scrollable::default(t, s);
        let (mut h, mut v) = (false, false);
        if let scrollable::Status::Hovered { is_horizontal_scrollbar_hovered: x, is_vertical_scrollbar_hovered: y, .. } | scrollable::Status::Dragged { is_horizontal_scrollbar_dragged: x, is_vertical_scrollbar_dragged: y, .. } = s {
            (h, v) = (x, y);
        }
        let rail = |on: bool| scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller { background: c.muted.scale_alpha(if on { 0.7 } else { 0.35 }).into(), border: iced::border::rounded(3) },
        };
        scrollable::Style { vertical_rail: rail(v), horizontal_rail: rail(h), gap: None, ..default }
    })
}

fn thin() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(7).scroller_width(7))
}

fn tip<'a>(e: impl Into<El<'a>>, label: &'a str) -> El<'a> {
    iced::widget::tooltip(e, container(text(label).size(12)).padding([3, 7]).style(raised), iced::widget::tooltip::Position::Bottom).into()
}

fn row_menu(path: &Path) -> El<'_> {
    let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let item = |label, m| button(text(label)).width(Length::Fill).padding([4, 10]).style(flat(false)).on_press(m);
    let items = column![
        item("New File…", Message::NewIn(folder.to_path_buf(), false)),
        item("New Folder…", Message::NewIn(folder.to_path_buf(), true)),
        item("Rename…", Message::Rename(path.to_path_buf())),
    ];
    container(items).width(170).padding(5).style(raised).into()
}

// ── The code ────────────────────────────────────────────────────────────

fn code(app: &App) -> El<'_> {
    let Some(doc) = app.doc() else { return welcome(app) };
    let tabs = app.docs.iter().map(|d| tab(d, Some(d.id) == app.active));
    let side = scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3));
    let mut head = row![container(scrolling(row(tabs)).direction(side)).width(Length::Fill)].align_y(alignment::Vertical::Center);
    if app.previews.is_empty() {
        head = head.push(container(export(app, &View::Score)).padding([0, 6]));
    }
    let mut all = column![container(head).style(panel), across()];
    if doc.conflict {
        let banner = row![
            text("This file has changed on the disk, and here.").width(Length::Fill),
            action("Use the Disk's", Message::Reload(doc.id, true)),
            action("Keep Mine", Message::Reload(doc.id, false)),
        ];
        all = all.push(container(banner.spacing(8).align_y(alignment::Vertical::Center)).padding([6, 10])).push(across());
    }
    if app.find.open {
        all = all.push(finder(app)).push(across());
    }
    let editor = CodeEditor {
        id: EDITOR.into(),
        buffer: &doc.buffer,
        highlighter: &doc.highlighter,
        marks: &app.marks,
        hints: &app.hints,
        quiet: theme::of(&app.theme()).muted,
        found: &app.find.found,
        scroll: doc.scroll,
        metrics: app.metrics,
        dark: app.dark(),
        list_open: app.list.is_some(),
        covered: app.dialog.is_some() || app.menu.is_some() || app.popped.is_some(),
        on_action: Box::new(Message::Code),
    };
    all = all.push(container(stack![Element::from(editor), popup(app, doc)]).width(Length::Fill).height(Length::Fill).style(filled(|c| c.back)));
    container(all).width(Length::Fill).height(Length::Fill).clip(true).style(panel).into()
}

fn tab(d: &Doc, active: bool) -> El<'_> {
    let close = button(sign(if d.buffer.is_dirty() { "●" } else { "×" }).size(if d.buffer.is_dirty() { 9 } else { 13 }).center()).width(18).height(18).padding(0).style(flat(false)).on_press(Message::CloseTab(d.id));
    let label = row![text(d.name()).wrapping(text::Wrapping::None), close].spacing(6).align_y(alignment::Vertical::Center);
    let style = move |t: &Theme, s: button::Status| {
        let c = theme::of(t);
        let back = if active || s == button::Status::Hovered { c.hover } else { c.back };
        button::Style { background: Some(back.into()), text_color: if active { c.text } else { c.muted }, ..Default::default() }
    };
    let b = button(label).padding(Padding { top: 5.0, bottom: 5.0, left: 12.0, right: 6.0 }).style(style).on_press(Message::Tab(d.id));
    mouse_area(b).on_middle_press(Message::CloseTab(d.id)).into()
}

fn finder(app: &App) -> El<'_> {
    let f = &app.find;
    let here = app.doc().and_then(|d| f.found.iter().position(|r| *r == d.buffer.selection()));
    let count = match (f.needle.is_empty(), f.found.len(), here) {
        (true, ..) => String::new(),
        (_, 0, _) => "Not found".into(),
        (_, n, Some(i)) => format!("{} of {n}", i + 1),
        (_, n, None) => format!("{n} found"),
    };
    let small = |label, m| button(text(label)).padding([3, 9]).style(plain).on_press(m);
    let input = |hint, value, id: Option<&'static str>| {
        let i = field(hint, value).padding([4, 8]).font(app.metrics.font).width(Length::Fill);
        if let Some(id) = id { i.id(id) } else { i }
    };
    let find = row![input("Find", &f.needle, Some(FIND)).on_input(Message::Needle).on_submit(Message::FindNext), text(count).size(12).style(muted).width(70), small("Previous", Message::Run(Command::FindPrevious)), small("Next", Message::FindNext), button(sign("×")).padding([3, 7]).style(flat(false)).on_press(Message::CloseFind)];
    let replace = row![input("Replace with", &f.with, None).on_input(Message::With).on_submit(Message::ReplaceOne), small("Replace", Message::ReplaceOne), small("Replace All", Message::ReplaceAll)];
    container(column![find.spacing(6).align_y(alignment::Vertical::Center), replace.spacing(6)].spacing(6)).padding([6, 10]).into()
}

/// The completions, or what the mouse rests on.
fn popup<'a>(app: &'a App, doc: &'a Doc) -> El<'a> {
    let m = app.metrics;
    let gutter = m.gutter(doc.buffer.line_count());
    if let Some(l) = &app.list {
        let from = l.items.first().map_or(0, |i| i.replace.start);
        let (line, col) = doc.buffer.line_column(from);
        let height = (l.items.len().min(9) as f32) * LIST_ROW + 10.0;
        let y = line as f32 * m.line - doc.scroll.y;
        // Above the line when there is no room below.
        let y = if y + m.line + height > app.code_size().height && y > height { y - height - 2.0 } else { y + m.line + 2.0 };
        let pushed = app.hints.push(&doc.buffer.line_range(line), from, &m);
        let x = (gutter + col as f32 * m.digit + pushed - doc.scroll.x).min(gutter + app.code_size().width - 440.0).max(4.0);
        let rows = l.items.iter().enumerate().map(|(i, c)| {
            let label = row![text(&c.label).font(m.font).wrapping(text::Wrapping::None), text(&c.detail).size(12).style(muted).wrapping(text::Wrapping::None)].spacing(12).align_y(alignment::Vertical::Center);
            button(container(label).clip(true)).width(Length::Fill).height(LIST_ROW).padding([2, 8]).style(flat(i == l.chosen)).on_press(Message::Accept(i)).into()
        });
        let list = container(scrolling(column(rows).padding(padding::right(8))).id("completions").direction(thin())).width(430).height(height).padding(4).style(raised);
        return pin(opaque(list)).x(x).y(y).into();
    }
    if let Some(h) = &app.hover {
        let body = markdown::view_with(h.text.items(), help_settings(app), &Help);
        let size = app.code_size();
        let below = h.at.y + m.line < size.height * 0.6;
        let x = h.at.x.min(gutter + size.width - 500.0).max(4.0);
        let most = if below { size.height - h.at.y - m.line } else { h.at.y - 6.0 }.clamp(60.0, 320.0);
        let card = container(scrolling(container(body).padding(padding::right(10))).direction(thin())).max_width(490).max_height(most).padding(10).style(raised);
        return if below { pin(card).x(x).y(h.at.y + m.line).into() } else { container(pin(card).x(x)).align_bottom(h.at.y - 6.0).into() };
    }
    space().into()
}

/// Shows documentation in the editor's colours.
struct Help;

impl<'a> markdown::Viewer<'a, Message> for Help {
    fn on_link_click(url: markdown::Uri) -> Message {
        Message::OpenLink(url)
    }

    fn code_block(&self, settings: markdown::Settings, _language: Option<&'a str>, _code: &'a str, lines: &'a [markdown::Text]) -> El<'a> {
        let lines = lines.iter().map(|l| iced::widget::rich_text(l.spans(settings.style)).font(settings.style.code_block_font).size(settings.code_size).on_link_click(Self::on_link_click).into());
        container(column(lines)).padding([6, 9]).width(Length::Fill).style(|t: &Theme| container::Style { background: Some(theme::of(t).hover.into()), border: iced::border::rounded(4), ..Default::default() }).into()
    }
}

fn help_settings(app: &App) -> markdown::Settings {
    let c = theme::of(&app.theme());
    let style = markdown::Style {
        font: UI,
        inline_code_highlight: markdown::Highlight { background: c.hover.into(), border: iced::border::rounded(3) },
        inline_code_padding: padding::left(1).right(1),
        inline_code_color: c.text,
        inline_code_font: SIGNS,
        code_block_font: SIGNS,
        link_color: c.accent,
    };
    markdown::Settings { h1_size: 16.into(), h2_size: 15.into(), h3_size: 14.into(), h4_size: 13.into(), h5_size: 13.into(), h6_size: 13.into(), code_size: 12.5.into(), spacing: 8.into(), ..markdown::Settings::with_text_size(13, style) }
}

fn field<'a>(hint: &str, value: &str) -> text_input::TextInput<'a, Message> {
    text_input(hint, value).style(|t: &Theme, s| {
        let c = theme::of(t);
        let border = Border { color: if matches!(s, text_input::Status::Focused { .. }) { c.accent } else { c.edge }, width: 1.0, radius: 4.0.into() };
        text_input::Style { background: if s == text_input::Status::Disabled { c.hover } else { c.back }.into(), border, icon: c.muted, placeholder: c.muted, value: c.text, selection: c.selection }
    })
}

fn welcome(app: &App) -> El<'_> {
    let buttons = row![
        button(text("New Score…")).padding([7, 16]).style(primary).on_press(Message::Run(Command::New)),
        button(text("Open File…")).padding([7, 16]).style(plain).on_press(Message::Run(Command::OpenFile)),
        button(text("Open Folder…")).padding([7, 16]).style(plain).on_press(Message::Run(Command::OpenFolder)),
    ];
    let mut all = column![logo(&app.theme(), 460.0), buttons.spacing(8).wrap(), text("Start from a template").font(BOLD), templates()].spacing(16).max_width(620);
    if !app.settings.recent.is_empty() {
        let recent = app.settings.recent.iter().map(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let place = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
            button(row![text(name), text(place).size(12).style(muted).wrapping(text::Wrapping::None)].spacing(10).align_y(alignment::Vertical::Center)).padding([3, 8]).style(flat(false)).on_press(Message::Folder(p.clone())).into()
        });
        all = all.push(text("Recent folders").font(BOLD)).push(column(recent));
    }
    container(scrolling(container(all).padding(32).width(Length::Fill)).direction(thin())).width(Length::Fill).height(Length::Fill).style(filled(|c| c.back)).into()
}

fn templates<'a>() -> El<'a> {
    let cards = rastrum_ide::templates::TEMPLATES.iter().map(|t| button(column![text(t.title).font(BOLD), text(t.doc).size(12).style(muted)].spacing(3)).width(290).height(62).padding([7, 11]).style(plain).on_press(Message::Template(t.id)).into());
    row(cards).spacing(8).wrap().vertical_spacing(8).into()
}

// ── A preview ───────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
struct Shown(View);

impl std::fmt::Display for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            View::File => f.write_str("This file"),
            View::Score => f.write_str("Full score"),
            View::Part(p) => write!(f, "Part: {p}"),
            View::Layout(l) => write!(f, "Layout: {l}"),
        }
    }
}

fn preview<'a>(app: &'a App, p: &'a Preview) -> El<'a> {
    let id = p.id;
    let views: Vec<Shown> = [View::Score, View::File].into_iter().chain(app.layouts.iter().cloned().map(View::Layout)).chain(app.parts.iter().cloned().map(View::Part)).map(Shown).collect();
    // What fits: the arrow keys and the menus do the rest in a narrow pane.
    let room = |width: f32| p.size.width == 0.0 || p.size.width >= width;
    let small = |label, m| button(sign(label).center()).width(24).padding([2, 0]).style(flat(false)).on_press(m);
    let percent = if p.pages.is_some() { format!("{:.0}%", p.scale() * 75.0) } else { String::new() };
    let show = pick_list(views, Some(Shown(p.view.clone())), move |s| Message::Show(id, s.0)).padding([3, 8]).text_size(12.5).style(picker).menu_style(picker_menu);
    let mut head = row![container(if room(300.0) { show } else { show.width(Length::Fill) }).width(Length::Fill)].spacing(4).align_y(alignment::Vertical::Center);
    if room(430.0) {
        head = head.push(text(if p.error.is_none() && p.millis > 0.0 { format!("{:.0} ms", p.millis) } else { String::new() }).size(11).style(muted));
    }
    if room(270.0) {
        head = head.push(tip(small("−", Message::ZoomBy(id, 1.0 / 1.2)), "Smaller"));
        if room(380.0) {
            head = head.push(text(percent).size(12));
        }
        head = head.push(tip(small("+", Message::ZoomBy(id, 1.2)), "Larger"));
    }
    if room(330.0) {
        head = head.push(tip(button(text("Fit").size(12)).padding([3, 7]).style(flat(p.zoom == Zoom::Fit)).on_press(Message::ZoomTo(id, Zoom::Fit)), "As wide as the pane"));
    }
    head = head.push(export(app, &p.view)).push(tip(small("×", Message::ClosePreview(id)), "Close this preview"));
    let mut all = column![container(head).padding([4, 6]).height(34).center_y(34), across()];
    if let Some(e) = &p.error {
        // The problems panel has the whole story.
        let shown = if app.problems.iter().any(|p| p.severity == Severity::Error) {
            let n = app.problems.iter().filter(|p| p.severity == Severity::Error).count();
            let first = app.problems.iter().find(|p| p.severity == Severity::Error).expect("counted");
            format!("{}{}", first.message, if n > 1 { format!(" (and {} more)", n - 1) } else { String::new() })
        } else {
            e.lines().take(4).collect::<Vec<_>>().join("\n")
        };
        let bug = e.starts_with(report::BUG);
        let shown = if bug { format!("{}\nClick here to report it.", e.lines().next().unwrap_or_default()) } else { shown };
        let place = if bug { Some(Message::Run(Command::ReportBug)) } else { app.problems.iter().find(|p| p.severity == Severity::Error).map(|p| Message::Jump(p.path.clone(), p.range.clone())) };
        let style = |t: &Theme, _| {
            let c = theme::of(t);
            button::Style { background: Some(c.error.scale_alpha(0.12).into()), text_color: c.error, ..Default::default() }
        };
        all = all.push(button(text(shown).size(12.5)).width(Length::Fill).padding([5, 10]).style(style).on_press_maybe(place)).push(across());
    }
    let body: El = if p.no_music.is_some() && p.error.is_none() {
        // A file with nothing in it is waiting to be set up; one with
        // something in it has its reason not to show.
        let blank = app.blank().is_some();
        let (head, more) = if blank { ("This score is empty", "Choose who plays, and the wizard writes the staves for you.") } else { ("This score has no music yet", "Write a part, such as #part(flute)[ c4 d e f ], or start another score:") };
        let start = button(text(if blank { "Set Up This Score…" } else { "New Score…" })).padding([7, 16]).style(if blank { primary } else { plain }).on_press(Message::Run(Command::New));
        let guide = column![text(head).size(15).font(BOLD), text(more).style(muted), start, space().height(4), text("Start from a template").font(BOLD), templates()].spacing(12).max_width(620);
        scrolling(container(guide).padding(24).width(Length::Fill)).direction(thin()).height(Length::Fill).into()
    } else if p.pages.is_some() {
        let pages = Pages {
            places: p.places(),
            images: p.images.iter().map(|i| i.as_ref().map(|i| &i.handle)).collect(),
            width: p.width(),
            highlight: p.highlight,
            night: app.night(),
            on_click: Box::new(move |page, x, y| Message::Click(id, page, x, y)),
            on_zoom: Box::new(move |up| Message::ZoomBy(id, if up { 1.12 } else { 1.0 / 1.12 })),
        };
        let bar = scrollable::Scrollbar::new().width(9).scroller_width(9);
        scrolling(pages).id(p.scroll_id()).direction(scrollable::Direction::Both { vertical: bar, horizontal: bar }).width(Length::Fill).height(Length::Fill).on_scroll(move |v| Message::PreviewScrolled(id, { let o = v.absolute_offset(); Vector::new(o.x, o.y) })).into()
    } else {
        let what = if app.doc().is_none() { "The score you open shows here." } else if p.error.is_some() { "Once the errors are fixed, the score shows here." } else { "Engraving…" };
        container(text(what).style(muted)).center(Length::Fill).into()
    };
    let body = sensor(container(body).width(Length::Fill).height(Length::Fill).style(filled(|c| c.back))).key(id).on_show(move |s| Message::PreviewSized(id, s)).on_resize(move |s| Message::PreviewSized(id, s));
    container(all.push(body)).width(Length::Fill).height(Length::Fill).clip(true).style(panel).into()
}

const EXPORT: f32 = 210.0;

/// The export button. Its menu has the choices of the other editors.
fn export<'a>(app: &'a App, view: &View) -> El<'a> {
    let can = app.state(Command::Export("pdf")).0;
    let label = row![text("Export").size(12.5), sign("▾").size(12).style(muted)].spacing(5).align_y(alignment::Vertical::Center);
    button(label).padding([3, 8]).style(plain).on_press_maybe(can.then(|| Message::PopUp(PopUp::Export(view.clone())))).into()
}

fn export_menu<'a>(app: &App, view: &View) -> El<'a> {
    let item = |label, c: Command, m| button(text(label)).width(Length::Fill).padding([4, 10]).style(flat(false)).on_press_maybe(app.state(c).0.then_some(m));
    let format = |label, f| item(label, Command::Export(f), Message::Export(view.clone(), f));
    let items = column![
        format("PDF…", "pdf"),
        format("SVG…", "svg"),
        format("PNG…", "png"),
        format("MusicXML…", "musicxml"),
        format("Compressed MusicXML…", "mxl"),
        format("MIDI…", "mid"),
        container(across()).padding([4, 8]),
        item("Full Score and Parts", Command::ExportParts, Message::Run(Command::ExportParts)),
    ];
    container(items).width(EXPORT).padding(5).style(raised).into()
}

/// The list a picker opens.
fn picker_menu(t: &Theme) -> menu::Style {
    let c = theme::of(t);
    menu::Style {
        background: c.raised.into(),
        border: Border { color: c.edge, width: 1.0, radius: 4.0.into() },
        text_color: c.text,
        selected_text_color: if c.dark { c.back } else { iced::Color::WHITE },
        selected_background: c.accent.into(),
        shadow: Default::default(),
    }
}

fn choice(t: &Theme, s: radio::Status) -> radio::Style {
    let c = theme::of(t);
    let (radio::Status::Active { is_selected } | radio::Status::Hovered { is_selected }) = s;
    radio::Style { border_color: if is_selected { c.accent } else { c.edge }, dot_color: c.accent, ..radio::default(t, s) }
}

fn picker(t: &Theme, s: pick_list::Status) -> pick_list::Style {
    let c = theme::of(t);
    let hover = matches!(s, pick_list::Status::Hovered | pick_list::Status::Opened { .. });
    pick_list::Style { text_color: c.text, placeholder_color: c.muted, handle_color: c.muted, background: if hover { c.hover } else { c.raised }.into(), border: Border { color: c.border, width: 1.0, radius: 5.0.into() } }
}

// ── Below ───────────────────────────────────────────────────────────────

fn problems(app: &App) -> El<'_> {
    let rows = app.problems.iter().map(|p| {
        let name = p.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let kind = match p.severity {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Info => "Note",
        };
        let mut words = column![text(&p.message)];
        for n in &p.notes {
            words = words.push(text(n).size(12).style(muted));
        }
        let place = text(format!("{name}:{}:{}{}{}", p.line, p.column, if p.code.is_empty() { "" } else { "  " }, p.code)).size(12).style(muted);
        let mut line = row![text(kind).font(BOLD).size(12).width(62).style(severity(p.severity)), words.width(Length::Fill), place].spacing(8);
        for f in &p.fixes {
            line = line.push(button(text(&f.title).size(12)).padding([1, 8]).style(plain).on_press(Message::Fix(p.path.clone(), f.range.clone(), f.replacement.clone())));
        }
        button(line).width(Length::Fill).padding([4, 12]).style(flat(false)).on_press(Message::Jump(p.path.clone(), p.range.clone())).into()
    });
    let body: El = if app.problems.is_empty() { container(text("No problems.").style(muted)).padding([6, 12]).into() } else { scrolling(column(rows).width(Length::Fill)).direction(thin()).into() };
    let head = row![text("Problems").font(BOLD), space().width(Length::Fill), button(sign("×")).padding([1, 6]).style(flat(false)).on_press(Message::Run(Command::Problems))].align_y(alignment::Vertical::Center);
    container(column![container(head).padding([4, 12]), body]).width(Length::Fill).height(170).style(panel).into()
}

fn status(app: &App) -> El<'_> {
    let count = |s: Severity| app.problems.iter().filter(|p| p.severity == s).count();
    let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
    let say = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let small = |t: String| text(t).size(12);
    let mut items = row![].spacing(14).align_y(alignment::Vertical::Center);
    if app.doc().is_some() {
        let label = match (errors, warnings) {
            (0, 0) => small("No problems".into()),
            (0, w) => small(say(w, "warning")).style(severity(Severity::Warning)),
            (e, 0) => small(say(e, "error")).style(severity(Severity::Error)),
            (e, w) => small(format!("{}, {}", say(e, "error"), say(w, "warning"))).style(severity(Severity::Error)),
        };
        items = items.push(button(label).padding([1, 6]).style(flat(false)).on_press(Message::Run(Command::Problems)));
    }
    if let Some((message, wrong)) = &app.status {
        let t = small(message.clone()).wrapping(text::Wrapping::None);
        items = items.push(container(if *wrong { t.style(coloured(|c| c.error)) } else { t.style(muted) }).width(Length::Fill).clip(true));
    } else {
        items = items.push(space().width(Length::Fill));
    }
    if let Some(d) = app.doc() {
        if let Some(p) = app.place() {
            items = items.push(small(p));
        }
        let (l, c) = d.buffer.line_column(d.buffer.cursor());
        items = items.push(small(format!("Line {}, column {}", l + 1, c + 1)).style(muted));
    }
    // The layouts, always at hand.
    let many = app.previews.len().max(2);
    let layouts = [("Code".into(), Layout::Code), ("Code + 1".into(), Layout::Previews(1)), (format!("Code + {many}"), Layout::Previews(many)), ("Preview".into(), Layout::PreviewOnly)];
    let layouts = layouts.into_iter().map(|(name, l)| button(small(name)).padding([1, 6]).style(flat(app.layout() == Some(l))).on_press(Message::Run(Command::Layout(l))).into());
    items = items.push(row(layouts).spacing(2)).push(button(small("Add Preview".into())).padding([1, 8]).style(plain).on_press(Message::Run(Command::AddPreview)));
    container(items).padding([2, 8]).height(26).center_y(26).width(Length::Fill).style(panel).into()
}

// ── Dialogs ─────────────────────────────────────────────────────────────

fn dialog<'a>(app: &'a App, d: &'a Dialog) -> El<'a> {
    let title = |t| text(t).size(18).font(BOLD);
    let cancel = || button(text("Cancel")).padding([6, 14]).style(plain).on_press(Message::CloseDialog);
    let ok = |label| button(text(label)).padding([6, 14]).style(primary);
    let right = |r: row::Row<'a, Message>| container(r.spacing(8)).align_right(Length::Fill);
    match d {
        Dialog::Unsaved(after) => {
            let names = app.unsaved_names(after);
            let ask = if let [one] = &names[..] { format!("Save the changes to {one}?") } else { format!("Save the changes to {} files?", names.len()) };
            let lost = if names.len() > 1 { format!("{}. ", names.join(", ")) } else { String::new() };
            let leave = if *after == After::Quit { "Quit Without Saving" } else { "Don't Save" };
            column![title(ask), text(format!("{lost}What you wrote is lost if you don't.")).style(muted), right(row![button(text(leave)).padding([6, 14]).style(plain).on_press(Message::SaveThen(false)), cancel(), ok("Save").on_press(Message::SaveThen(true))])].spacing(14).width(460).into()
        }
        Dialog::Templates => column![title("New score from a template".into()), templates(), right(row![cancel()])].spacing(14).width(588).into(),
        Dialog::Line(l) => {
            let lines = app.doc().map_or(0, |d| d.buffer.line_count());
            column![title("Go to line".into()), field(&format!("1 to {lines}, or line:column"), l).id(FIELD).on_input(Message::Field).on_submit(Message::Submit).padding(8), right(row![cancel(), ok("Go").on_press(Message::Submit)])].spacing(14).width(320).into()
        }
        Dialog::Name { folder, make_folder, rename, name, error } => {
            let (head, go) = match (rename, make_folder) {
                (Some(_), _) => ("Rename", "Rename"),
                (_, true) => ("New folder", "Create"),
                _ => ("New file", "Create"),
            };
            let mut all = column![title(head.into()), text(format!("In {}", folder.display())).size(12).style(muted), field("Name", name).id(FIELD).on_input(Message::Field).on_submit(Message::Submit).padding(8)].spacing(12).width(400);
            if let Some(e) = error {
                all = all.push(text(e).style(coloured(|c| c.error)));
            }
            all.push(right(row![cancel(), ok(go).on_press(Message::Submit)])).into()
        }
        Dialog::About => {
            let all = column![
                logo(&app.theme(), 320.0),
                text(format!("Desktop editor, version {}", env!("CARGO_PKG_VERSION"))),
                text("Music engraving from text, built on Typst. Apache-2.0. The bundled Bravura and Noto fonts are under the SIL Open Font License.").style(muted),
                right(row![action("Documentation", Message::Run(Command::Documentation)), action("GitHub", Message::Run(Command::Website)), ok("Close").on_press(Message::CloseDialog)]),
            ];
            all.spacing(12).width(440).into()
        }
        Dialog::Preferences => preferences(app),
        Dialog::SetUp(s) => set_up(s),
        Dialog::Report(r) => report(app, r),
        Dialog::Wizard(w) => wizard::wizard(app, w),
    }
}

/// A colour to choose as the accent, with a ring around the chosen one.
fn swatch<'a>(name: &'a str, a: Accent, chosen: bool) -> El<'a> {
    let dot = button(space()).width(20).height(20).on_press(Message::Accent(a)).style(move |t: &Theme, _| button::Style {
        background: Some(a.color(theme::of(t).dark).into()),
        border: Border { radius: 10.0.into(), ..Default::default() },
        ..Default::default()
    });
    let ring = container(dot).padding(3).style(move |t: &Theme| {
        let color = if chosen { theme::of(t).text } else { iced::Color::TRANSPARENT };
        container::Style { border: Border { color, width: 1.5, radius: 13.0.into() }, ..Default::default() }
    });
    tooltip(ring, container(text(name).size(12)).padding([3, 7]).style(raised), tooltip::Position::Bottom).into()
}

fn preferences(app: &App) -> El<'_> {
    let s = &app.settings;
    let label = |t| text(t).width(130);
    let themes = row(Choice::ALL.map(|c| radio(c.to_string(), c, Some(s.theme), |c| Message::Run(Command::Theme(c))).size(15).spacing(6).style(choice).into())).spacing(16);
    let accents = row(Accent::ALL.map(|(name, a)| swatch(name, a, s.accent == a))).spacing(2);
    let own = field("#rrggbb", &app.accent).on_input(Message::AccentText).font(SIGNS).size(13).width(84).padding([4, 7]);
    let size = row![button(sign("−")).padding([3, 9]).style(plain).on_press(Message::CodeSize(s.code_size - 1.0)), text(format!("{:.0}", s.code_size)).width(28).center(), button(sign("+")).padding([3, 9]).style(plain).on_press(Message::CodeSize(s.code_size + 1.0))].spacing(4).align_y(alignment::Vertical::Center);
    let fonts = pick_list(&app.fonts[..], Some(&s.code_font), Message::CodeFont).width(280).padding([5, 9]).style(picker).menu_style(picker_menu).menu_height(260);
    let mut saving = row![label("Auto save"), pick_list(AutoSave::ALL, Some(s.auto_save), Message::AutoSave).width(200).padding([5, 9]).style(picker).menu_style(picker_menu)].align_y(alignment::Vertical::Center);
    if s.auto_save == AutoSave::AfterDelay {
        let step = |sign_: &'static str, by: i64| button(sign(sign_)).padding([3, 9]).style(plain).on_press(Message::AutoSaveDelay(s.auto_save_delay.saturating_add_signed(by)));
        saving = saving.push(space::horizontal()).push(row![step("−", -500), text(format!("{} s", s.auto_save_delay as f32 / 1000.0)).width(42).center(), step("+", 500)].spacing(4).align_y(alignment::Vertical::Center));
    }
    let sample = container(text("#part(flute)[ c'4 ef8( d) | r2 ]").font(app.metrics.font).size(s.code_size)).padding(10).width(Length::Fill).style(filled(|c| c.back));
    let hints = &s.inlay_hints;
    let chosen = ["every", "line", "off"].into_iter().find(|b| *b == hints.bar_numbers);
    let bars = row([("Every bar", "every"), ("First on a line", "line"), ("None", "off")].map(|(l, b)| radio(l, b, chosen, Message::BarNumbers).size(15).spacing(6).style(choice).into())).spacing(14);
    let prefix = field("m.", &hints.bar_prefix).on_input(Message::BarPrefix).font(app.metrics.font).size(13).width(52).padding([4, 7]);
    column![
        text("Preferences").size(18).font(BOLD),
        row![label("Theme"), themes].align_y(alignment::Vertical::Center),
        row![label("Accent color"), accents, space::horizontal(), own].align_y(alignment::Vertical::Center),
        checkbox(s.dark_pages).label("With the dark theme, the previews are light on dark too").on_toggle(|_| Message::Run(Command::DarkPages)),
        row![label("Code font"), fonts].align_y(alignment::Vertical::Center),
        row![label("Code size"), size].align_y(alignment::Vertical::Center),
        sample,
        row![label("Bar number hints"), bars, space::horizontal(), prefix].align_y(alignment::Vertical::Center),
        row![
            label("Other hints"),
            row![
                checkbox(hints.pitches).label("Pitches").on_toggle(|_| Message::Run(Command::Hints(Hints::Pitches))),
                checkbox(hints.durations).label("Carried-over durations").on_toggle(|_| Message::Run(Command::Hints(Hints::Durations))),
            ]
            .spacing(16),
        ]
        .align_y(alignment::Vertical::Center),
        saving,
        checkbox(s.follow_cursor).label("The previews show what is written at the cursor").on_toggle(|_| Message::Run(Command::FollowCursor)),
        checkbox(s.sync_scroll).label("The code follows the preview as you scroll it").on_toggle(|_| Message::Run(Command::SyncScroll)),
        container(button(text("Done")).padding([6, 14]).style(primary).on_press(Message::CloseDialog)).align_right(Length::Fill),
    ]
    .spacing(14)
    .width(470)
    .into()
}

fn report<'a>(app: &'a App, r: &'a Report) -> El<'a> {
    use report::{Message as M, Part, Stage};
    let send = Message::Report;
    let title = |t| text(t).size(18).font(BOLD);
    let other = |label, m| button(text(label)).padding([6, 14]).style(plain).on_press(m);
    let first = |label, m: Option<M>| button(text(label)).padding([6, 14]).style(primary).on_press_maybe(m.map(send));
    let copy = || other(if r.copied { "Copied" } else { "Copy Report" }, send(M::Copy));
    let problem = |all: iced::widget::Column<'a, Message>| match &r.problem {
        Some(p) => all.push(text(p).style(coloured(|c| c.error))),
        None => all,
    };
    match &r.stage {
        Stage::Filed(url) => {
            let all = column![
                title("Thank you for the report"),
                text("It is on Rastrum's list of issues, where you can see what becomes of it. You need no account to read it."),
                button(text(url).size(12.5).style(coloured(|c| c.accent))).padding(0).style(button::text).on_press(send(M::Look)),
            ];
            return problem(all).push(row![space::horizontal(), other("Open in Browser", send(M::Look)), first("Done", Some(M::Finish))].spacing(8)).spacing(14).width(560).into();
        }
        Stage::Form(link) => {
            let next = if link.paste {
                "The report is too long to hand over in a link, so it is on your clipboard. In the form that opened in your browser, paste it in place of the text there, then create the issue."
            } else {
                "The report is in the form that opened in your browser. Read it over and create the issue there. Until you do, nothing is sent."
            };
            let mut all = column![title("Finish on GitHub"), text(next)];
            if !r.chosen().is_empty() {
                all = all.push(text("A link cannot hold the pictures and files. They are in the folder that opened: drag them into the form."));
            }
            all = all.push(text("If GitHub asks you to sign in and the form is then empty, copy the report from here.").style(muted));
            return problem(all).push(row![other("Back", send(M::Back)), space::horizontal(), copy(), other("Open Again", send(M::Form)), first("Done", Some(M::Finish))].spacing(8)).spacing(14).width(560).into();
        }
        Stage::Writing => {}
    }
    let what = text_editor(&r.what).placeholder("What did you do, what happened, and what did you expect instead?").on_action(move |a| send(M::Edit(a))).padding(8).height(88).style(|t: &Theme, s| {
        let c = theme::of(t);
        let border = Border { color: if matches!(s, text_editor::Status::Focused { .. }) { c.accent } else { c.edge }, width: 1.0, radius: 4.0.into() };
        text_editor::Style { background: c.back.into(), border, placeholder: c.muted, value: c.text, selection: c.selection }
    });
    let parts = r.parts().into_iter().map(|(p, on)| {
        let label = match p {
            Part::Preview => "What the preview shows, as a picture".to_string(),
            Part::Export => format!("The last export: {}", r.facts.export.as_ref().map(|(e, _)| e.as_str()).unwrap_or_default()),
            Part::Messages => "The messages shown now".into(),
            Part::Crash => "Where Rastrum crashed".into(),
            Part::System => "Version, system and graphics".into(),
            Part::Score => format!("The source of the score, {}", r.facts.score.as_ref().map(|(n, _)| n.as_str()).unwrap_or_default()),
        };
        checkbox(on).label(label).on_toggle(move |b| Message::Report(M::Include(p, b))).size(15).text_size(12.5).into()
    });
    let mut inside = column![text(&r.body).font(SIGNS).size(11.5)].spacing(8);
    for f in r.chosen() {
        if let Some(p) = &f.picture {
            inside = inside.push(iced::widget::image(p.clone()).width(Length::Fill));
        }
    }
    let whole = container(scrolling(container(inside).padding(padding::all(8).right(16)).width(Length::Fill)).direction(thin())).height(170).width(Length::Fill).style(filled(|c| c.back));
    let mut all = column![].spacing(10).padding(padding::right(14));
    if r.crashed {
        all = all.push(text("Rastrum closed unexpectedly the last time. If you report it, it can be fixed. What you were doing helps, if you remember."));
    }
    let all = all
        .push(field("The bug in a few words", &r.title).id(FIELD).on_input(move |t| send(M::Title(t))).padding(8))
        .push(what)
        .push(text("Add to the report").font(BOLD))
        .push(column(parts).spacing(6))
        .push(text("What will be public").font(BOLD))
        .push(whole);
    // Leaves room for the title and the buttons in a low window.
    let room = (app.settings.window.1 - if r.problem.is_some() { 260.0 } else { 210.0 }).max(120.0);
    let ready = r.ready();
    let how = if r.relay.is_some() { "This files the report as an issue on GitHub, which anyone can read. You need no account." } else { "This opens GitHub in your browser with the report filled in. You need a GitHub account, and anyone can read the issue." };
    let mut buttons = row![other("Similar Issues", send(M::Similar)), copy()].spacing(8);
    if r.relay.is_some() {
        buttons = buttons.push(button(text("Use My GitHub")).padding([6, 14]).style(plain).on_press_maybe(ready.then_some(send(M::Form))));
    }
    buttons = buttons.push(space::horizontal()).push(button(text(if r.crashed { "Don't Report" } else { "Cancel" })).padding([6, 14]).style(plain).on_press_maybe((!r.sending).then_some(Message::CloseDialog)));
    buttons = buttons.push(if r.relay.is_some() { first(if r.sending { "Sending…" } else { "Send Report" }, ready.then_some(M::Send)) } else { first("Continue on GitHub", ready.then_some(M::Form)) });
    let main = column![title(if r.crashed { "Report the crash" } else { "Report a bug" }), text(how).size(12.5).style(muted), container(scrolling(all.width(Length::Fill)).direction(thin())).max_height(room)];
    problem(main).push(buttons).spacing(12).width(640).into()
}

fn set_up(s: &SetUp) -> El<'_> {
    use setup::Message as M;
    let title = |t| text(t).size(18).font(BOLD);
    if let Some(run) = &s.run {
        let steps = run.plan.steps.iter().zip(&run.statuses).map(|(step, status)| {
            let (mark, note) = match status {
                Status::Waiting => ("○", None),
                Status::Running => ("▸", None),
                Status::Finished(Outcome::Done) => ("●", None),
                Status::Finished(Outcome::Kept(why)) => ("●", Some(why.clone())),
                Status::Finished(Outcome::Skipped) => ("−", Some("skipped, since an earlier step failed".into())),
                Status::Finished(Outcome::Failed(e)) => ("×", Some(e.clone())),
            };
            let failed = matches!(status, Status::Finished(Outcome::Failed(_)));
            let done = matches!(status, Status::Finished(Outcome::Done | Outcome::Kept(_)));
            let mark = sign(mark).width(18);
            let mark = if failed { mark.style(coloured(|c| c.error)) } else if done { mark.style(coloured(|c| c.accent)) } else { mark.style(muted) };
            let mut words = column![text(&step.title)];
            if let Some(n) = note {
                words = words.push(text(n).size(12).style(move |t: &Theme| if failed { coloured(|c| c.error)(t) } else { muted(t) }));
            }
            row![mark, words].into()
        });
        let head = match (run.done, run.failed(), run.plan.steps.is_empty()) {
            (false, ..) => "Installing…".to_string(),
            (_, 0, true) => "Nothing was chosen".into(),
            (_, 0, _) => "Rastrum is set up".into(),
            (_, n, _) => format!("{n} step{} failed", if n == 1 { "" } else { "s" }),
        };
        let mut all = column(steps).spacing(5).padding(padding::right(12));
        if run.done {
            for n in &run.plan.notes {
                all = all.push(space().height(4)).push(text(&n.title).font(BOLD));
                for l in &n.lines {
                    all = all.push(text(l).size(12.5));
                }
            }
        }
        let last = text(run.log.last().filter(|_| !run.done).cloned().unwrap_or_default()).size(11.5).style(muted).wrapping(text::Wrapping::None);
        let close = button(text("Done")).padding([6, 14]).style(primary).on_press_maybe(run.done.then_some(Message::CloseDialog));
        return column![title(head), scrolling(all.width(Length::Fill)).direction(thin()).height(Length::Shrink), container(last).clip(true), container(close).align_right(Length::Fill)].spacing(12).width(600).into();
    }

    let send = |m: M| Message::SetUp(m);
    let head = |t| text(t).font(BOLD).size(14);
    let hint = |t: String| text(t).size(12).style(muted);
    let mut typst = row![radio("Built in", TypstSource::Embedded, Some(s.source), move |t| send(M::Typst(t))).size(15).spacing(6).style(choice)].spacing(18);
    let why = s.typst.system_problem();
    if why.is_none() {
        let version = s.typst.system.as_ref().map(|(_, v)| format!("The Typst I have ({v})")).unwrap_or_default();
        typst = typst.push(radio(version, TypstSource::System, Some(s.source), move |t| send(M::Typst(t))).size(15).spacing(6).style(choice));
    }
    let mut command = column![
        checkbox(s.command).label("Install the rastrum command, for the terminal and for other editors").on_toggle(move |b| send(M::Command(b))),
        row![text("In").width(50), field("", &s.folder).on_input_maybe(s.command.then_some(move |f| send(M::Folder(f)))).padding([4, 8]), button(text("Browse…")).padding([4, 10]).style(plain).on_press_maybe(s.command.then(|| send(M::Browse)))].spacing(6).align_y(alignment::Vertical::Center),
        row![text("Typst").width(56), typst].align_y(alignment::Vertical::Center),
    ]
    .spacing(8);
    if let Some(why) = why {
        command = command.push(hint(format!("The command cannot use a Typst of yours: {}.", why.replace('`', ""))));
    }
    let languages = s.languages.iter().enumerate().map(|(i, (l, on, yours))| {
        let size = fonts::megabytes(l.font.size());
        checkbox(*on).label(format!("{} ({size}{})", l.name, if *yours { ", your system" } else { "" })).on_toggle(move |b| Message::SetUp(M::Language(i, b))).size(15).text_size(12.5).width(285).into()
    });
    let music = s.music_fonts.iter().enumerate().map(|(i, (m, on))| checkbox(*on).label(format!("{} ({})", m.name, fonts::megabytes(m.pack.size()))).on_toggle(move |b| Message::SetUp(M::MusicFont(i, b))).size(15).text_size(12.5).width(285).into());
    let editors = s.editors.iter().enumerate().map(|(i, (f, on))| {
        let c = checkbox(*on).label(f.id.name()).on_toggle(move |b| Message::SetUp(M::Editor(i, b))).size(15).text_size(12.5).width(230);
        row![c, text(f.found.as_ref().map_or("not found".into(), |w| format!("found: {w}"))).size(12).style(muted)].into()
    });
    let all = column![
        head("The rastrum command"),
        command,
        head("Typst"),
        checkbox(s.package).label("Install the Typst package, to #import \"@local/rastrum\" in Typst documents").on_toggle(move |b| send(M::Package(b))),
        head("Other editors to set up for Rastrum"),
        column(editors).spacing(5),
        head("Music fonts"),
        hint("Bravura, the default, is built in.".into()),
        row(music).wrap().vertical_spacing(5),
        head("Fonts for the languages in your scores"),
        hint("Latin, Greek and Cyrillic need none: Noto Serif is built in.".into()),
        row(languages).wrap().vertical_spacing(5),
    ]
    .spacing(9)
    .padding(padding::right(14));
    let mut below = row![].spacing(8).align_y(alignment::Vertical::Center);
    below = below.push(match (&s.problem, s.download()) {
        (Some(p), _) => text(p).style(coloured(|c| c.error)).width(Length::Fill),
        (_, 0) => text("").width(Length::Fill),
        (_, n) => text(format!("The fonts are a download of {}.", fonts::megabytes(n))).size(12).style(muted).width(Length::Fill),
    });
    below = below.push(button(text("Not Now")).padding([6, 14]).style(plain).on_press(Message::CloseDialog)).push(button(text("Install")).padding([6, 14]).style(primary).on_press(send(M::Install)));
    column![
        title("Set up Rastrum".into()),
        text("The editor is ready to use as it is, with its documentation. Choose what else to install; Help → Set Up Rastrum… opens this again.".replace('→', ">")).style(muted),
        scrolling(all.width(Length::Fill)).direction(thin()).height(Length::Fill),
        below,
    ]
    .spacing(12)
    .width(640)
    .max_width(640)
    .into()
}

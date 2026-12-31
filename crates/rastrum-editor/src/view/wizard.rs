//! The new score wizard (`crate::wizard`).

use rastrum_core::instruments::Family;
use rastrum_ide::ensemble::{names, PRESETS};
use rastrum_ide::project::{keys, Files, Music, Paper};

use iced::widget::column;

use super::*;
use crate::wizard::{movement_field, Message as M, Step, Wizard, SEARCH, TEXT, UPBEATS};

/// Something to choose from a list, and what it is called there.
#[derive(Clone, Debug)]
struct Named<T>(T, String);

impl<T: PartialEq> PartialEq for Named<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> std::fmt::Display for Named<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

const FAMILIES: [(Family, &str); 10] = [
    (Family::Woodwind, "Woodwinds"),
    (Family::Saxophone, "Saxophones"),
    (Family::Brass, "Brass"),
    (Family::Percussion, "Percussion"),
    (Family::Keyboard, "Keyboards"),
    (Family::PluckedStrings, "Plucked strings"),
    (Family::Voice, "Voices"),
    (Family::Strings, "Strings"),
    (Family::Rhythm, "Rhythm section"),
    (Family::World, "World"),
];

fn family(f: Family) -> &'static str {
    FAMILIES.iter().find(|(g, _)| *g == f).map_or("", |(_, n)| n)
}

fn send(m: M) -> Message {
    Message::Wizard(m)
}

fn small<'a>(t: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(t).size(12).style(muted)
}

fn select<'a, T: Clone + PartialEq + 'a>(all: Vec<Named<T>>, now: Option<Named<T>>, to: impl Fn(T) -> M + 'a) -> pick_list::PickList<'a, Named<T>, Vec<Named<T>>, Named<T>, Message> {
    pick_list(all, now, move |n: Named<T>| send(to(n.0))).padding([5, 9]).style(picker).menu_style(picker_menu)
}

/// The height the wizard takes, if the window has it.
const HEIGHT: f32 = 660.0;

pub fn wizard<'a>(app: &'a App, w: &'a Wizard) -> El<'a> {
    let steps = Step::ALL.iter().enumerate().map(|(i, (s, name))| {
        let here = w.step == *s;
        let label = text(format!("{}  {name}", i + 1)).font(if here { BOLD } else { UI });
        let open = i == 0 || w.unfinished(Step::ALL[i - 1].0).is_none();
        button(label).padding([4, 10]).style(flat(here)).on_press_maybe((open || here).then(|| send(M::Go(*s)))).into()
    });
    let head = row![text("New score").size(18).font(BOLD), space::horizontal(), row(steps).spacing(4)].align_y(alignment::Vertical::Center);
    let body = match w.step {
        Step::Players => players(app, w),
        Step::Music => music(w),
        Step::Files => files(w),
    };
    let missing = w.missing(w.step);
    // Nothing is wrong yet where nothing was written; and the shorthand says
    // itself what is wrong with it.
    let said = w.problem.clone().or(missing.clone().filter(|_| w.step != Step::Players));
    let mut buttons = row![].spacing(8).align_y(alignment::Vertical::Center);
    buttons = match said {
        Some(p) => buttons.push(text(p).size(12.5).style(coloured(|c| c.error)).width(Length::Fill)),
        None => buttons.push(small(summary(w)).width(Length::Fill)),
    };
    buttons = buttons.push(button(text("Cancel")).padding([6, 14]).style(plain).on_press(Message::CloseDialog));
    if w.step != Step::Players {
        let back = if w.step == Step::Files { Step::Music } else { Step::Players };
        buttons = buttons.push(button(text("Back")).padding([6, 14]).style(plain).on_press(send(M::Go(back))));
    }
    let go = if w.step == Step::Files { ("Create", Message::CreateScore) } else { ("Next", send(M::Next)) };
    buttons = buttons.push(button(text(go.0)).padding([6, 18]).style(primary).on_press_maybe(missing.is_none().then_some(go.1)));
    // The dialog's margins.
    let height = (app.settings.window.1 - 90.0).clamp(300.0, HEIGHT);
    column![head, across(), container(body).height(Length::Fill), across(), buttons].spacing(12).width(860).height(height).into()
}

fn summary(w: &Wizard) -> String {
    match w.setup.players.len() {
        0 => String::new(),
        1 => "1 player".into(),
        n => format!("{n} players"),
    }
}

// ── The players ─────────────────────────────────────────────────────────

fn players<'a>(app: &'a App, w: &'a Wizard) -> El<'a> {
    let presets: Vec<Named<usize>> = PRESETS.iter().enumerate().map(|(i, p)| Named(i, format!("{}: {}", p.group, p.title))).collect();
    let now = w.preset().map(|i| Named(i, PRESETS[i].title.into()));
    let start = select(presets, now, M::Preset).placeholder("Choose an ensemble…").width(270).menu_height(300);
    let written = field("2.2.2.2 - 4.2.3.1 - timp.perc(2) - hp - strings, or SATB.pf, or 2vn.va.vc", &w.text).id(TEXT).on_input(|t| send(M::Text(t))).on_submit(send(M::Next)).font(app.metrics.font).size(13).padding(8);
    let said: El = if let Some(t) = &w.trouble {
        // The place, as far as one line can show it.
        let at = w.text.get(t.at.clone()).filter(|s| !s.trim().is_empty() && !t.message.contains(*s)).map(|s| format!(" (at “{s}”)")).unwrap_or_default();
        text(format!("{}{at}", t.message)).size(12).style(coloured(|c| c.error)).into()
    } else if !w.notes.is_empty() {
        small(w.notes.join(" ")).into()
    } else {
        small("Players in the shorthand of orchestras, bands and choirs. It follows the list below, and the list follows it.").into()
    };
    let top = row![start, column![written, said].spacing(4).width(Length::Fill)].spacing(10);
    column![top, row![instruments(w), who(w)].spacing(14).height(Length::Fill)].spacing(12).into()
}

/// The instruments to add.
fn instruments(w: &Wizard) -> El<'_> {
    let head: El = match w.player().filter(|_| w.doubling) {
        Some(p) => row![text(format!("What else does the {} player play?", p.instrument().name)).size(12.5).style(coloured(|c| c.accent)).width(Length::Fill), button(text("Cancel").size(12)).padding([1, 8]).style(plain).on_press(send(M::Doubling(false)))].align_y(alignment::Vertical::Center).into(),
        None => text("Add a player").font(BOLD).into(),
    };
    let families: Vec<Named<Option<Family>>> = std::iter::once(Named(None, "All families".into())).chain(FAMILIES.iter().map(|(f, n)| Named(Some(*f), n.to_string()))).collect();
    let family_now = Named(w.family, w.family.map_or("All families", family).into());
    let search = field("Search", &w.search).id(SEARCH).on_input(|t| send(M::Search(t))).on_submit(send(M::PickFirst)).padding([5, 8]).width(Length::Fill);
    let found = w.found();
    let mut list = column![].width(Length::Fill).padding(padding::right(10));
    let mut last = None;
    for i in &found {
        if w.search.trim().is_empty() && last != Some(i.family) {
            last = Some(i.family);
            list = list.push(container(small(family(i.family)).font(BOLD)).padding(Padding { top: 8.0, bottom: 2.0, left: 8.0, right: 0.0 }));
        }
        let b = button(row![text(i.name).width(Length::Fill), small("+").font(SIGNS)].align_y(alignment::Vertical::Center));
        list = list.push(b.width(Length::Fill).padding([3, 8]).style(flat(false)).on_press(send(M::Pick(i.id))));
    }
    if found.is_empty() {
        list = list.push(container(small("No instrument is called that.")).padding(8));
    }
    let box_ = container(scrolling(list).direction(thin())).width(Length::Fill).height(Length::Fill).padding(4).style(well);
    column![container(head).height(24).center_y(24), row![search, select(families, Some(family_now), M::Family).width(150)].spacing(6), box_].spacing(6).width(Length::FillPortion(5)).into()
}

/// The players there are.
fn who(w: &Wizard) -> El<'_> {
    let all = &w.setup.players;
    let mut head = row![text("Players").font(BOLD).width(Length::Fill)].spacing(6).align_y(alignment::Vertical::Center);
    if !all.is_empty() {
        let small = |label, m| button(text(label).size(12)).padding([2, 8]).style(plain).on_press(send(m));
        head = head.push(tip(small("Score Order", M::Sort), "Put the players in the usual order")).push(small("Remove All", M::Clear));
    }
    let mut list = column![].width(Length::Fill).padding(padding::right(10));
    let mut last = None;
    for (i, (p, n)) in all.iter().zip(names(all)).enumerate() {
        let on = w.selected == Some(i);
        let group = if p.solo { "Soloists" } else { family(p.instrument().family) };
        if last != Some(group) {
            last = Some(group);
            list = list.push(container(small(group).font(BOLD)).padding(Padding { top: 8.0, bottom: 2.0, left: 8.0, right: 0.0 }));
        }
        let mut words = row![text(n.name).wrapping(text::Wrapping::None)].spacing(8).align_y(alignment::Vertical::Center);
        let also: Vec<&str> = p.doubles.iter().filter_map(|d| rastrum_core::instruments::lookup(d)).map(|d| d.name).collect();
        // A name of its own does not say what is played.
        let mut plays = vec![];
        if p.name.is_some() {
            plays.push(p.instrument().name.to_string());
        }
        plays.extend(also.iter().map(|d| if p.name.is_some() { d.to_string() } else { format!("+ {d}") }));
        if !plays.is_empty() {
            words = words.push(small(plays.join(", ")).wrapping(text::Wrapping::None));
        }
        let tool = |s, label, m| tip(button(sign(s).size(13).center()).width(24).padding([1, 0]).style(flat(false)).on_press(send(m)), label);
        let mut line = row![container(words).width(Length::Fill).clip(true)].align_y(alignment::Vertical::Center);
        if on {
            line = line.push(tool("↑", "Move up", M::Move(i, true))).push(tool("↓", "Move down", M::Move(i, false)));
        }
        line = line.push(tool("+", "One more like this", M::Another(i))).push(tool("×", "Remove", M::Remove(i)));
        list = list.push(button(line).width(Length::Fill).padding(Padding { top: 1.0, bottom: 1.0, left: 8.0, right: 2.0 }).style(flat(on)).on_press(send(M::Select(i))));
    }
    let inside: El = if all.is_empty() {
        container(text("Click instruments on the left, choose an ensemble, or write one above.").style(muted).center()).center(Length::Fill).padding(24).into()
    } else {
        scrolling(list).direction(thin()).into()
    };
    let mut side = column![container(head).height(24).center_y(24), container(inside).width(Length::Fill).height(Length::Fill).padding(4).style(well)].spacing(6).width(Length::FillPortion(6));
    if let Some(p) = w.player() {
        side = side.push(details(w, p));
    }
    side.into()
}

/// What can be said about the selected player.
fn details<'a>(w: &'a Wizard, p: &'a rastrum_ide::ensemble::Player) -> El<'a> {
    let usual = names(&w.setup.players).swap_remove(w.selected.unwrap_or(0)).name;
    let name = field(&usual, p.name.as_deref().unwrap_or_default()).on_input(|t| send(M::Name(t))).padding([4, 8]).width(Length::Fill);
    let solo = checkbox(p.solo).label("Soloist").on_toggle(|b| send(M::Solo(b))).size(15);
    let mut doubles = row![text("Also plays").width(76)].spacing(6).align_y(alignment::Vertical::Center);
    for (k, d) in p.doubles.iter().enumerate() {
        let name = rastrum_core::instruments::lookup(d).map_or(*d, |i| i.name);
        doubles = doubles.push(button(row![text(name).size(12), sign("×").size(12)].spacing(5).align_y(alignment::Vertical::Center)).padding([2, 7]).style(plain).on_press(send(M::Undouble(k))));
    }
    doubles = doubles.push(button(text("Add…").size(12)).padding([2, 8]).style(plain).on_press(send(M::Doubling(true))));
    column![row![text("Name").width(76), name, solo].spacing(6).align_y(alignment::Vertical::Center), doubles.wrap().vertical_spacing(4)].spacing(6).into()
}

fn well(t: &Theme) -> container::Style {
    let c = theme::of(t);
    container::Style { background: Some(c.back.into()), border: Border { color: c.border, width: 1.0, radius: 5.0.into() }, ..Default::default() }
}

// ── The music ───────────────────────────────────────────────────────────

fn label<'a>(t: &'a str) -> El<'a> {
    text(t).width(120).into()
}

fn line_of<'a>(name: &'a str, what: impl Into<El<'a>>) -> El<'a> {
    row![label(name), what.into()].align_y(alignment::Vertical::Center).into()
}

fn music(w: &Wizard) -> El<'_> {
    let s = &w.setup;
    let input = |hint: &str, value: &str, to: fn(String) -> M| field(hint, value).on_input(move |t| send(to(t))).on_submit(send(M::Next)).padding([6, 8]);
    let keys: Vec<Named<String>> = keys().into_iter().map(|(k, n)| Named(k, n)).collect();
    let key = keys.iter().find(|k| k.0 == s.key).cloned();
    let upbeats: Vec<Named<&'static str>> = UPBEATS.iter().map(|(u, n)| Named(*u, n.to_string())).collect();
    let upbeat = upbeats.iter().find(|u| u.0 == s.upbeat).cloned();
    let notes = s.music == Music::Notes;
    let pick = |name, on: bool| radio(name, on, Some(notes), |on| send(M::Notes(on))).size(15).spacing(6).style(choice);
    let starts = row![pick("Empty bars:", false), input("8", &w.bars, M::Bars).width(56), space().width(10), pick("A few notes, to try it out", true)].spacing(8).align_y(alignment::Vertical::Center);
    let mut movements = column![].spacing(6);
    for (i, m) in s.movements.iter().enumerate() {
        let title = field(&format!("Title of movement {}, or nothing", i + 1), m).id(movement_field(i)).on_input(move |t| send(M::Movement(i, t))).on_submit(send(M::AddMovement)).padding([5, 8]).width(400);
        movements = movements.push(row![text(format!("{}.", i + 1)).width(24), title, button(sign("×")).padding([2, 8]).style(flat(false)).on_press(send(M::RemoveMovement(i)))].spacing(4).align_y(alignment::Vertical::Center));
    }
    let add = button(text(if s.movements.is_empty() { "Divide into Movements" } else { "Add a Movement" })).padding([4, 12]).style(plain).on_press(send(M::AddMovement));
    movements = movements.push(add);
    let all = column![
        line_of("Title", input("Untitled", &s.title, M::Title).id(FIELD).width(424)),
        line_of("Composer", input("", &s.composer, M::Composer).width(424)),
        line_of("Key", select(keys, key, M::Key).width(200).menu_height(300)),
        line_of("Time signature", row![input("None", &s.time, M::Time).width(90), space().width(24), text("Upbeat"), select(upbeats, upbeat, M::Upbeat).width(150)].spacing(8).align_y(alignment::Vertical::Center)),
        line_of("Tempo", input("Andante", &s.tempo, M::Tempo).width(200)),
        line_of("Starts with", starts),
        row![container(label("Movements")).padding(padding::top(5)), movements],
    ]
    .spacing(12)
    .padding(padding::right(14));
    scrolling(all.width(Length::Fill)).direction(thin()).height(Length::Fill).into()
}

// ── The files ───────────────────────────────────────────────────────────

fn files(w: &Wizard) -> El<'_> {
    let shape = w.shape();
    let pick = |name, about, f| {
        let r = radio(name, f, Some(shape), |f| send(M::Shape(f))).size(15).spacing(8).style(choice);
        column![r, container(small(about)).padding(padding::left(23))].spacing(2).into()
    };
    let mut shapes = vec![
        pick("One file", "Everything together: for small scores", Files::One),
        pick("A folder with a file for each player", "For large ensembles: each part is written, and exported, by itself", Files::Players),
    ];
    if !w.setup.movements.is_empty() {
        shapes.push(pick("A folder with a file for each movement", "For smaller ensembles in several movements", Files::Movements));
    }
    let name = w.name();
    let place = w.place();
    let folder = shape != Files::One;
    let input = |hint: &str, value: &str, to: fn(String) -> M| field(hint, value).on_input(move |t| send(to(t))).padding([6, 8]);
    let papers: Vec<Named<Paper>> = [(Paper::Auto, "As large as the music"), (Paper::A4, "A4, and A3 for a large score"), (Paper::Letter, "Letter, and tabloid for a large score")].map(|(p, n)| Named(p, n.into())).into();
    let paper = papers.iter().find(|p| p.0 == w.setup.paper).cloned();
    let mut left = column![
        column(shapes).spacing(10),
        space().height(2),
        line_of(if folder { "Folder name" } else { "File name" }, input("", &name, M::FileName).id(FIELD).on_submit(Message::CreateScore).width(Length::Fill)),
        line_of("In", row![input("", &place, M::Place).width(Length::Fill), button(text("Browse…")).padding([5, 10]).style(plain).on_press(send(M::Browse))].spacing(6)),
        line_of("Paper", select(papers, paper, M::Paper).width(Length::Fill)),
    ]
    .spacing(10)
    .padding(padding::right(14));
    if w.setup.can_condense() {
        left = left.push(checkbox(w.setup.condensed).label("In the full score, players of one instrument share staves").on_toggle(|b| send(M::Condensed(b))));
    }
    if w.setup.transposes() {
        left = left.push(checkbox(w.setup.concert).label("The full score is at concert pitch").on_toggle(|b| send(M::Concert(b))));
    }
    let mut tree = column![].spacing(3).padding(padding::right(10));
    if folder {
        tree = tree.push(text(format!("{name}/")).font(SIGNS).size(12.5));
    }
    let mut paths: Vec<String> = w.files().into_iter().map(|f| f.0).collect();
    // Folders after the files, as the explorer would not, but with what is
    // opened first on top.
    paths.sort_by_key(|p| p.contains('/'));
    let mut before: Vec<String> = vec![];
    for p in &paths {
        let steps: Vec<&str> = p.split('/').collect();
        for (d, s) in steps.iter().enumerate() {
            let is_file = d + 1 == steps.len();
            let path = steps[..=d].join("/");
            if is_file || !before.contains(&path) {
                before.push(path);
                let depth = d + usize::from(folder);
                let t = text(format!("{}{s}{}", "   ".repeat(depth), if is_file { "" } else { "/" })).font(SIGNS).size(12.5);
                tree = tree.push(if is_file { t } else { t.style(muted) });
            }
        }
    }
    let right = column![text("What will be created").font(BOLD), container(scrolling(tree.width(Length::Fill)).direction(thin())).padding(10).width(Length::Fill).height(Length::Fill).style(well)].spacing(6).width(Length::FillPortion(5));
    row![container(scrolling(left.width(Length::Fill)).direction(thin())).width(Length::FillPortion(8)), right].spacing(12).height(Length::Fill).into()
}

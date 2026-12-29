//! The Rastrum desktop editor: a file explorer, the source and live
//! previews side by side.
//!
//! `rastrum-editor [FILE or FOLDER…]` opens those; without arguments it
//! opens what was open last.

// No console window beside the editor on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod buffer;
mod bundle;
mod code;
mod complete;
mod docs;
mod explorer;
mod highlight;
mod logo;
mod menu;
mod native;
mod pages;
mod panes;
mod relay;
mod report;
mod settings;
mod setup;
mod theme;
mod view;
mod worker;

use std::borrow::Cow;
use std::path::PathBuf;

use app::App;

static MONO: &[u8] = include_bytes!("../../../assets/fonts/noto-sans-mono/NotoSansMono[wdth,wght].ttf");
/// `bold.py` made it: only fonts of one weight are drawn well in bold.
static BOLD: &[u8] = include_bytes!("../packaging/NotoSans-SemiBold.ttf");
static ICON: &[u8] = include_bytes!("../packaging/icon-128.rgba");

fn main() -> iced::Result {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if let Some(flag) = args.first().and_then(|a| a.to_str()).filter(|a| a.starts_with('-')) {
        match flag {
            "--version" | "-V" => println!("rastrum-editor {}", env!("CARGO_PKG_VERSION")),
            _ => println!("The Rastrum desktop editor.\n\nUsage: rastrum-editor [FILE or FOLDER]…\n\nWithout arguments it opens what was open last."),
        }
        return Ok(());
    }
    report::catch_crashes();
    let size = settings::Settings::load().window;
    let fonts: Vec<Cow<'static, [u8]>> = rastrum_cli::session::bundled_fonts().map(Cow::Owned).chain([Cow::Borrowed(MONO), Cow::Borrowed(BOLD)]).collect();
    iced::application(move || App::new(&args), App::update, view::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .settings(iced::Settings { id: Some("rastrum-editor".into()), fonts, default_font: view::UI, default_text_size: 13.0.into(), antialiasing: true, ..Default::default() })
        .window(iced::window::Settings {
            size: iced::Size::new(size.0.max(640.0), size.1.max(420.0)),
            min_size: Some(iced::Size::new(520.0, 360.0)),
            icon: iced::window::icon::from_rgba(ICON.to_vec(), 128, 128).ok(),
            exit_on_close_request: false,
            ..Default::default()
        })
        .run()
}

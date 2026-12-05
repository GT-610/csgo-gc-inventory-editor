#![windows_subsystem = "windows"]

pub mod app;
pub mod config;
pub mod core;
pub mod i18n;
pub mod inventory;
pub mod online_data;
pub mod rcon;
pub mod settings;
mod ui;

use iced::Size;

fn main() -> iced::Result {
    iced::application(ui::Desktop::boot, ui::Desktop::update, ui::Desktop::view)
        .title(ui::Desktop::title)
        .theme(ui::Desktop::theme)
        .font(include_bytes!("../assets/GCEditorMono-Regular.ttf").as_slice())
        .default_font(iced::Font::with_name("GC Editor Mono"))
        .window(iced::window::Settings {
            size: Size::new(1080.0, 740.0),
            min_size: Some(Size::new(740.0, 500.0)),
            ..iced::window::Settings::default()
        })
        .run()
}

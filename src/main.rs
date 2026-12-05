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

/// The system UI font family for each platform.
///
/// iced loads every installed system font and falls back per glyph, so a name
/// here only picks the *default* family for the interface itself. Text the user
/// types (custom names, search terms) keeps working for any script because
/// cosmic-text substitutes a font that covers the missing glyphs.
#[cfg(target_os = "windows")]
const UI_FONT: &str = "Segoe UI";
#[cfg(target_os = "macos")]
const UI_FONT: &str = "SF Pro Text";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const UI_FONT: &str = "Noto Sans";

fn main() -> iced::Result {
    iced::application(ui::Desktop::boot, ui::Desktop::update, ui::Desktop::view)
        .title(ui::Desktop::title)
        .theme(ui::Desktop::theme)
        .default_font(iced::Font::with_name(UI_FONT))
        .window(iced::window::Settings {
            size: Size::new(1080.0, 740.0),
            min_size: Some(Size::new(740.0, 500.0)),
            ..iced::window::Settings::default()
        })
        .run()
}

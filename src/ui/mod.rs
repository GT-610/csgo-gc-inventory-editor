mod dialog;
mod inventory_page;
mod rcon_page;
mod settings_page;
mod storage_page;

use crate::app::{CsgoInventoryEditor, Page};
use crate::i18n::set_language;
use crate::settings::Theme;
use crate::tr;
use iced::futures::channel::{mpsc, oneshot};
use iced::widget::{button, column, container, row, text};
use iced::{Element, Fill, Task};
use std::sync::{Arc, Mutex};

use inventory_page::{InventoryMessage, InventoryView};
use rcon_page::{RconForm, RconMessage};
use settings_page::{SettingsForm, SettingsMessage};
use storage_page::{StorageMessage, StorageView};

/// Receives the worker-completion notifications a test worker sends.
#[cfg(test)]
pub(crate) type TestReceiver = mpsc::UnboundedReceiver<()>;

/// An unbounded channel of the same type the desktop registers as its worker
/// notifier, so tests can observe the notification a worker sends.
#[cfg(test)]
pub(crate) fn test_channel() -> (mpsc::UnboundedSender<()>, TestReceiver) {
    mpsc::unbounded()
}

#[derive(Default)]
pub(crate) struct Desktop {
    state: Option<CsgoInventoryEditor>,
    inventory: InventoryView,
    rcon: RconForm,
    storage: StorageView,
    settings: SettingsForm,
    load_failure: Option<String>,
}

#[derive(Clone, Default)]
pub(crate) struct Loaded(Arc<Mutex<Option<CsgoInventoryEditor>>>);

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Loaded(..)")
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Loaded(Loaded),
    BackgroundReady,
    Navigate(Page),
    Inventory(InventoryMessage),
    Rcon(RconMessage),
    Storage(StorageMessage),
    Settings(SettingsMessage),
}

impl Desktop {
    pub(crate) fn boot() -> (Self, Task<Message>) {
        let (send, receive) = oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("load-game-files".into())
            .spawn(move || {
                let _ = send.send(CsgoInventoryEditor::load());
            });
        let load = Task::perform(receive, |result| {
            Message::Loaded(Loaded(Arc::new(Mutex::new(result.ok()))))
        });
        (Self::default(), load)
    }

    pub(crate) fn title(&self) -> String {
        if let Some(state) = &self.state {
            set_language(&state.current_language);
        }
        tr!("app-title")
    }

    pub(crate) fn theme(&self) -> Option<iced::Theme> {
        match self.state.as_ref().map(|state| state.settings.theme) {
            Some(Theme::Light) => Some(iced::Theme::Light),
            Some(Theme::Dark) => Some(iced::Theme::Dark),
            _ => None,
        }
    }

    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        if let Message::Loaded(loaded) = message {
            let Some(mut state) = loaded.0.lock().ok().and_then(|mut value| value.take()) else {
                self.load_failure = Some("The game-file loader stopped unexpectedly.".into());
                return Task::none();
            };
            let (notify, events) = mpsc::unbounded();
            state.set_worker_notify(notify);
            self.inventory.refresh(&state);
            self.state = Some(state);
            return Task::run(events, |_| Message::BackgroundReady);
        }

        let Some(state) = &mut self.state else {
            return Task::none();
        };
        set_language(&state.current_language);
        match message {
            Message::Loaded(_) => unreachable!(),
            Message::BackgroundReady => {
                state.check_online_data_result();
                state.check_rcon_connect_result();
                state.check_rcon_command_result();
                self.inventory.refresh(state);
            }
            Message::Navigate(page) => {
                self.inventory.cancel_bulk_skin_add_if_open(state);
                state.current_page = page;
                state.close_select_window();
            }
            Message::Inventory(message) => {
                let picked = matches!(message, InventoryMessage::Pick(_));
                let purpose = state.select_window_purpose;
                self.inventory.update(state, message);
                if picked
                    && !state.select_window_open
                    && let Some(purpose) = purpose
                {
                    self.rcon.picker_applied(purpose);
                }
            }
            Message::Rcon(message) => {
                rcon_page::update(state, &mut self.rcon, message);
                self.inventory.reset_picker_page();
            }
            Message::Storage(message) => {
                if self.storage.update(state, message) {
                    self.inventory.refresh(state);
                }
            }
            Message::Settings(message) => {
                let previous_language = state.current_language.clone();
                settings_page::update(state, &mut self.settings, message);
                if previous_language != state.current_language {
                    self.inventory.refresh(state);
                }
            }
        }
        Task::none()
    }

    pub(crate) fn view(&self) -> Element<'_, Message> {
        let Some(state) = &self.state else {
            return container(text(
                self.load_failure
                    .as_deref()
                    .unwrap_or("Loading game files…"),
            ))
            .center(Fill)
            .into();
        };
        set_language(&state.current_language);

        let tabs = row([
            tab(state, Page::Inventory, "sidebar-inventory"),
            tab(state, Page::Rcon, "sidebar-rcon"),
            tab(state, Page::Storage, "sidebar-storage"),
            tab(state, Page::Settings, "sidebar-settings"),
        ])
        .spacing(8);
        let content = if state.select_window_open {
            self.inventory.picker(state).map(Message::Inventory)
        } else {
            match state.current_page {
                Page::Inventory => self.inventory.view(state).map(Message::Inventory),
                Page::Rcon => rcon_page::view(state, &self.rcon).map(Message::Rcon),
                Page::Storage => self.storage.view(state).map(Message::Storage),
                Page::Settings => settings_page::view(state, &self.settings).map(Message::Settings),
            }
        };
        let mut shell = column![tabs]
            .spacing(12)
            .padding(16)
            .width(Fill)
            .height(Fill);
        if let Some(message) = &state.status_message {
            shell = shell.push(
                text(message)
                    .size(14)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );
        }
        shell.push(content).into()
    }
}

fn tab(state: &CsgoInventoryEditor, page: Page, key: &str) -> Element<'static, Message> {
    button(text(tr!(key)))
        .style(if state.current_page == page {
            button::primary
        } else {
            button::secondary
        })
        .on_press(Message::Navigate(page))
        .into()
}

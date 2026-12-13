use crate::config::{Config, ConfigLoader};
use crate::core::GameDir;
use crate::i18n::set_language;
use crate::inventory::vdf::VdfValue;
use crate::inventory::{
    AVAILABLE_ATTRIBUTES, GameTranslation, Inventory, InventoryLoader, ItemAttribute, ItemsGame,
    ItemsGameLoader, LanguageFileParser, get_attribute_fluent_key,
};
use crate::online_data::{
    DataProvider, OnlineGameData, fetch_online_data_with_progress, load_cached_data,
    save_cached_data,
};
use crate::rcon::RconClient;
use crate::rcon::inventory::{InventoryCommand, InventoryResponse};
use crate::settings::Settings;
use crate::tr;
use iced::futures::channel::mpsc::UnboundedSender;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

// Type alias for select window items: (id, name, optional_color)
pub type SelectWindowItem = (String, String, Option<String>);
pub type SelectWindowItems = Vec<SelectWindowItem>;

// Type alias for online data fetch result: (data, timestamp, language)
pub type OnlineDataFetchResult = Result<(OnlineGameData, String, String), String>;
pub type RconConnectResult = Result<RconClient, String>;
pub type RconCommandResult = (RconClient, Option<InventoryCommand>, Result<String, String>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectWindowPurpose {
    AddItem,
    AddWeaponCase,
    EditItemDef,
    SelectPaintKit,
    SelectMusicDef,
    SelectStickerKit,
    SelectGraffitiTint,
    AddAttribute,
    BulkSkinWeapon,
    BulkSkinPaintKit,
    RconItemDef,
    RconPaintKit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Rarity {
    Default = 0,
    Consumer = 1,
    Industrial = 2,
    MilSpec = 3,
    Restricted = 4,
    Classified = 5,
    Covert = 6,
    Contraband = 7,
}

impl Rarity {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Rarity::Consumer,
            2 => Rarity::Industrial,
            3 => Rarity::MilSpec,
            4 => Rarity::Restricted,
            5 => Rarity::Classified,
            6 => Rarity::Covert,
            7 => Rarity::Contraband,
            _ => Rarity::Default,
        }
    }

    pub fn color(&self) -> Option<iced::Color> {
        match self {
            Rarity::Default => None,
            Rarity::Consumer => Some(iced::Color::from_rgb8(176, 195, 217)),
            Rarity::Industrial => Some(iced::Color::from_rgb8(94, 152, 217)),
            Rarity::MilSpec => Some(iced::Color::from_rgb8(75, 105, 255)),
            Rarity::Restricted => Some(iced::Color::from_rgb8(136, 71, 255)),
            Rarity::Classified => Some(iced::Color::from_rgb8(211, 44, 230)),
            Rarity::Covert => Some(iced::Color::from_rgb8(235, 75, 75)),
            Rarity::Contraband => Some(iced::Color::from_rgb8(228, 174, 57)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemTemplate {
    Empty,
    NormalWeapon,
    StatTrakWeapon,
    NormalMusicKit,
    StatTrakMusicKit,
    WeaponCase,
}

impl ItemTemplate {
    pub fn create_item(&self, id: u64, def_index: u32) -> crate::inventory::Item {
        let mut attributes = HashMap::new();
        let mut quality = 4;

        match self {
            ItemTemplate::Empty => {}
            ItemTemplate::NormalWeapon => {
                attributes.insert(ItemAttribute::SkinPaintIndex.id(), "0".to_string());
                attributes.insert(ItemAttribute::SkinPaintSeed.id(), "0".to_string());
                attributes.insert(ItemAttribute::SkinPaintWear.id(), "0.001".to_string());
            }
            ItemTemplate::StatTrakWeapon => {
                quality = 9;
                attributes.insert(ItemAttribute::SkinPaintIndex.id(), "0".to_string());
                attributes.insert(ItemAttribute::SkinPaintSeed.id(), "0".to_string());
                attributes.insert(ItemAttribute::SkinPaintWear.id(), "0.001".to_string());
                attributes.insert(ItemAttribute::StatTrakCount.id(), "0".to_string());
                attributes.insert(ItemAttribute::StatTrakType.id(), "0".to_string());
            }
            ItemTemplate::NormalMusicKit => {
                attributes.insert(ItemAttribute::MusicID.id(), "0".to_string());
                attributes.insert(ItemAttribute::StatTrakCount.id(), "0".to_string());
                attributes.insert(ItemAttribute::StatTrakType.id(), "1".to_string());
            }
            ItemTemplate::StatTrakMusicKit => {
                quality = 9;
                attributes.insert(ItemAttribute::MusicID.id(), "0".to_string());
                attributes.insert(ItemAttribute::StatTrakCount.id(), "0".to_string());
                attributes.insert(ItemAttribute::StatTrakType.id(), "1".to_string());
            }
            ItemTemplate::WeaponCase => {}
        }

        if def_index == crate::inventory::storage::STORAGE_UNIT_DEF_INDEX {
            use crate::inventory::storage::{
                ATTRIBUTE_STORAGE_ITEM_COUNT, ATTRIBUTE_STORAGE_MODIFIED_AT,
            };
            attributes.insert(ATTRIBUTE_STORAGE_ITEM_COUNT, "0".into());
            attributes.insert(ATTRIBUTE_STORAGE_MODIFIED_AT, "0".into());
        }

        crate::inventory::Item {
            id,
            // New items start unacknowledged; the client clears bit 30 by
            // sending CMsgSetItemPositions with a real position.
            inventory: crate::inventory::INVENTORY_UNACKNOWLEDGED_INVALID,
            def_index,
            level: 1,
            quality,
            flags: 0,
            origin: 0,
            in_use: 0,
            rarity: if matches!(self, ItemTemplate::WeaponCase) {
                1
            } else {
                0
            },
            custom_name: None,
            attributes,
            equipped_state: HashMap::new(),
            passthrough: std::collections::BTreeMap::new(),
        }
    }

    pub fn create_music_kit(&self, id: u64, music_id: u32) -> crate::inventory::Item {
        let mut attributes = HashMap::new();
        let mut quality = 4;

        match self {
            ItemTemplate::NormalMusicKit => {
                attributes.insert(ItemAttribute::MusicID.id(), music_id.to_string());
                attributes.insert(ItemAttribute::StatTrakCount.id(), "0".to_string());
                attributes.insert(ItemAttribute::StatTrakType.id(), "1".to_string());
            }
            ItemTemplate::StatTrakMusicKit => {
                quality = 9;
                attributes.insert(ItemAttribute::MusicID.id(), music_id.to_string());
                attributes.insert(ItemAttribute::StatTrakCount.id(), "0".to_string());
                attributes.insert(ItemAttribute::StatTrakType.id(), "1".to_string());
            }
            _ => {}
        }

        crate::inventory::Item {
            id,
            inventory: crate::inventory::INVENTORY_UNACKNOWLEDGED_INVALID,
            def_index: 1314,
            level: 1,
            quality,
            flags: 0,
            origin: 0,
            in_use: 0,
            rarity: 3,
            custom_name: None,
            attributes,
            equipped_state: HashMap::new(),
            passthrough: std::collections::BTreeMap::new(),
        }
    }

    pub fn is_music_kit(&self) -> bool {
        matches!(
            self,
            ItemTemplate::NormalMusicKit | ItemTemplate::StatTrakMusicKit
        )
    }

    pub fn is_weapon_case(&self) -> bool {
        matches!(self, ItemTemplate::WeaponCase)
    }
}

#[derive(Debug, Default, PartialEq, Clone, Copy)]
pub enum Page {
    #[default]
    Inventory,
    Rcon,
    Storage,
    Settings,
}

#[derive(Debug, Default, PartialEq, Clone, Copy)]
pub enum RuntimeMode {
    #[default]
    OfflineEdit,
    LiveRcon,
}

#[derive(Debug, Default, PartialEq, Clone, Copy)]
pub enum SettingsPage {
    #[default]
    Config,
    Settings,
    About,
}

#[derive(Clone)]
pub struct EditItemState {
    pub def_index: u32,
    pub level: String,
    pub custom_name: String,
    pub rarity: u32,
    pub quality: u32,
    pub attributes: HashMap<u32, String>,
}

pub struct CsgoInventoryEditor {
    pub inventory: Inventory,
    pub items_game: Arc<ItemsGame>,
    pub translations: Arc<GameTranslation>,
    /// Item ids with an open tab, in the order the tabs were opened.
    pub open_item_windows: Vec<u64>,
    pub edit_item_states: HashMap<u64, EditItemState>,
    pub select_window_open: bool,
    pub select_window_purpose: Option<SelectWindowPurpose>,
    pub select_window_items: SelectWindowItems,
    pub select_window_search: String,
    pub select_window_title: String,
    pub select_window_key_header: String,
    pub select_window_value_header: String,
    pub select_window_for_item: Option<u64>,
    pub select_window_for_attr: Option<u32>,
    pub current_language: String,
    pub game_dir: Option<GameDir>,
    pub delete_confirm_item_id: Option<u64>,
    pub selected_template: Option<ItemTemplate>,
    pub show_template_modal: bool,
    pub settings: Settings,
    pub data_provider: DataProvider,
    pub is_loading_online: bool,
    online_data_receiver: Option<Receiver<OnlineDataFetchResult>>,
    pub current_page: Page,
    pub current_settings_page: SettingsPage,
    pub runtime_mode: RuntimeMode,
    pub rcon_ui: RconUiState,
    pub rcon_client: Option<RconClient>,
    rcon_connect_receiver: Option<Receiver<RconConnectResult>>,
    rcon_command_receiver: Option<Receiver<RconCommandResult>>,
    pub config: Config,
    pub status_message: Option<String>,
    cached_quality_names: Vec<(u32, String)>,
    cached_rarity_names: Vec<(u32, String)>,
    cached_sorted_inventory_indices: Vec<usize>,
    cached_item_indices_by_id: HashMap<u64, usize>,
    cached_item_display_names: RefCell<HashMap<u64, String>>,
    load_errors: Vec<String>,
    /// Recoverable problems: items that were skipped, duplicate ids, and so on.
    /// The readable part of the inventory remains available.
    load_warnings: Vec<String>,
    inventory_source: Option<String>,
    config_source: Option<String>,
    worker_notify: Option<UnboundedSender<()>>,
}

#[derive(Debug, Clone)]
pub struct RconUiState {
    pub address: String,
    pub port: u16,
    pub password: String,
    pub command_input: String,
    pub give_def_index: u32,
    pub give_count: u32,
    pub give_level: u32,
    pub give_quality: u32,
    pub give_rarity: u32,
    pub give_custom_name: String,
    pub give_paint: String,
    pub give_seed: String,
    pub give_wear: String,
    pub give_stattrak: String,
    pub remove_item_id: String,
    pub last_response: String,
    pub inventory_response: Option<InventoryResponse>,
    pub log: Vec<String>,
}

impl Default for RconUiState {
    fn default() -> Self {
        Self {
            address: "127.0.0.1".to_string(),
            port: 37016,
            password: String::new(),
            command_input: String::new(),
            give_def_index: 7,
            give_count: 1,
            give_level: 1,
            give_quality: 4,
            give_rarity: 0,
            give_custom_name: String::new(),
            give_paint: String::new(),
            give_seed: String::new(),
            give_wear: String::new(),
            give_stattrak: String::new(),
            remove_item_id: String::new(),
            last_response: String::new(),
            inventory_response: None,
            log: Vec::new(),
        }
    }
}

impl CsgoInventoryEditor {
    pub fn load() -> Self {
        let settings_result = Settings::load();
        let mut load_errors = Vec::new();
        let settings = settings_result.unwrap_or_else(|error| {
            load_errors.push(error);
            Settings::default()
        });

        let detected_game_dir = GameDir::new()
            .map_err(|error| load_errors.push(error.to_string()))
            .ok();
        let mut inventory_source = None;
        let mut load_warnings = Vec::new();
        let inventory = if let Some(ref game_dir) = detected_game_dir {
            let result = fs::read_to_string(
                game_dir
                    .path()
                    .join(crate::core::game_dir::INVENTORY_FILE_NAME),
            )
            .map_err(|error| error.to_string())
            .and_then(|source| {
                InventoryLoader::parse_from_str_with_warnings(&source)
                    .map(|(inventory, warnings)| (inventory, warnings, source))
                    .map_err(|error| error.to_string())
            });
            match result {
                Ok((inventory, warnings, source)) => {
                    if warnings.is_empty() {
                        inventory_source = Some(source);
                    }
                    load_warnings.extend(warnings.messages);
                    inventory
                }
                Err(error) => {
                    load_errors.push(format!("Failed to load inventory: {error}"));
                    Inventory::default()
                }
            }
        } else {
            Inventory::default()
        };

        for duplicate_id in inventory.duplicate_item_ids() {
            inventory_source = None;
            load_warnings.push(format!(
                "Item id {duplicate_id} appears more than once; csgo_gc renumbers duplicates on load"
            ));
        }

        let mut config_source = None;
        let config = if let Some(ref game_dir) = detected_game_dir {
            let config_path = game_dir.path().join("csgo_gc").join("config.txt");
            if config_path.exists() {
                match fs::read_to_string(&config_path)
                    .map_err(|error| error.to_string())
                    .and_then(|source| ConfigLoader::parse(&source).map(|config| (config, source)))
                {
                    Ok((config, source)) => {
                        config_source = Some(source);
                        config
                    }
                    Err(error) => {
                        load_errors.push(format!("Failed to load config: {error}"));
                        Config::default()
                    }
                }
            } else {
                Config::default()
            }
        } else {
            Config::default()
        };

        let mut items_game = ItemsGame::default();
        let mut translations = GameTranslation::default();

        if let Some(ref game_dir) = detected_game_dir {
            let items_game_path = resolve_item_schema_path(game_dir.path(), &config);
            if items_game_path.exists() {
                match ItemsGameLoader::load(&items_game_path) {
                    Ok(ig) => items_game = ig,
                    Err(e) => load_errors.push(format!(
                        "Failed to load item schema {}: {}",
                        items_game_path.display(),
                        e
                    )),
                }
            } else {
                load_errors.push(format!(
                    "Configured item schema not found: {}",
                    items_game_path.display()
                ));
            }

            let english_path = game_dir
                .path()
                .join("csgo")
                .join("resource")
                .join("csgo_english.txt");
            let chinese_path = game_dir
                .path()
                .join("csgo")
                .join("resource")
                .join("csgo_schinese.txt");
            let tchinese_path = game_dir
                .path()
                .join("csgo")
                .join("resource")
                .join("csgo_tchinese.txt");

            let lang_file = match settings.language.as_str() {
                "zh-Hans" => {
                    if chinese_path.exists() {
                        chinese_path
                    } else if tchinese_path.exists() {
                        tchinese_path
                    } else {
                        load_errors.push(
                            "Chinese language file not found, falling back to English".to_string(),
                        );
                        english_path
                    }
                }
                _ => {
                    if english_path.exists() {
                        english_path
                    } else {
                        load_errors.push("English language file not found".to_string());
                        english_path
                    }
                }
            };

            if lang_file.exists() {
                match LanguageFileParser::load(&lang_file) {
                    Ok(t) => translations = t,
                    Err(e) => load_errors.push(format!("Failed to load language file: {}", e)),
                }
            }
        }

        let items_game = Arc::new(items_game);
        let translations = Arc::new(translations);
        let rcon_ui = RconUiState {
            address: settings.rcon.address.clone(),
            port: settings.rcon.port,
            password: settings.rcon.password.clone(),
            ..RconUiState::default()
        };

        let mut app = Self {
            inventory,
            items_game: Arc::clone(&items_game),
            translations: Arc::clone(&translations),
            open_item_windows: Vec::new(),
            edit_item_states: HashMap::new(),
            select_window_open: false,
            select_window_purpose: None,
            select_window_items: Vec::new(),
            select_window_search: String::new(),
            select_window_title: String::new(),
            select_window_key_header: String::new(),
            select_window_value_header: String::new(),
            select_window_for_item: None,
            select_window_for_attr: None,
            current_language: settings.language.clone(),
            game_dir: detected_game_dir,
            delete_confirm_item_id: None,
            selected_template: None,
            show_template_modal: false,
            settings: settings.clone(),
            data_provider: DataProvider::Local {
                items_game: Arc::clone(&items_game),
                translations: Arc::clone(&translations),
            },
            is_loading_online: false,
            online_data_receiver: None,
            current_page: Page::default(),
            current_settings_page: SettingsPage::default(),
            runtime_mode: RuntimeMode::default(),
            rcon_ui,
            rcon_client: None,
            rcon_connect_receiver: None,
            rcon_command_receiver: None,
            config,
            status_message: None,
            cached_quality_names: Vec::new(),
            cached_rarity_names: Vec::new(),
            cached_sorted_inventory_indices: Vec::new(),
            cached_item_indices_by_id: HashMap::new(),
            cached_item_display_names: RefCell::new(HashMap::new()),
            load_errors,
            load_warnings,
            inventory_source,
            config_source,
            worker_notify: None,
        };

        // Try to load online data cache on startup
        if let Some((data, timestamp)) = load_cached_data(&settings.language) {
            app.data_provider = DataProvider::Online {
                data: Arc::new(data),
                items_game,
                translations,
            };
            app.settings.last_online_update = Some(timestamp);
        }

        app.refresh_display_metadata_cache();
        app.update_sorted_cache();
        app
    }

    pub fn switch_language(&mut self, language: &str) {
        self.current_language = language.to_string();
        self.settings.set_language(language.to_string());
        self.record_result(self.settings.save(), "save settings");
        set_language(language);

        if let Some(ref game_dir) = self.game_dir {
            let lang_file = if language == "zh-Hans" {
                game_dir
                    .path()
                    .join("csgo")
                    .join("resource")
                    .join("csgo_schinese.txt")
            } else {
                game_dir
                    .path()
                    .join("csgo")
                    .join("resource")
                    .join("csgo_english.txt")
            };

            if lang_file.exists() {
                match LanguageFileParser::load(&lang_file) {
                    Ok(t) => {
                        self.translations = Arc::new(t);
                        self.refresh_display_metadata_cache();
                    }
                    Err(e) => eprintln!("Failed to load language file: {}", e),
                }
            } else {
                eprintln!("Language file not found: {:?}", lang_file);
            }
        }
        self.cached_item_display_names.borrow_mut().clear();

        // Reload online data for the new language if currently using online mode
        if matches!(self.data_provider, DataProvider::Online { .. }) {
            if let Some((data, timestamp)) = load_cached_data(language) {
                self.data_provider = DataProvider::Online {
                    data: Arc::new(data),
                    items_game: Arc::clone(&self.items_game),
                    translations: Arc::clone(&self.translations),
                };
                self.settings.last_online_update = Some(timestamp);
                self.record_result(self.settings.save(), "save settings");
            } else {
                // No cache for new language, fall back to local mode
                self.data_provider = DataProvider::Local {
                    items_game: Arc::clone(&self.items_game),
                    translations: Arc::clone(&self.translations),
                };
            }
        } else {
            self.data_provider = DataProvider::Local {
                items_game: Arc::clone(&self.items_game),
                translations: Arc::clone(&self.translations),
            };
        }

        self.refresh_display_metadata_cache();
    }

    pub fn set_worker_notify(&mut self, notify: UnboundedSender<()>) {
        self.worker_notify = Some(notify);
    }

    pub fn can_edit_inventory(&self) -> bool {
        self.inventory_source.is_some() && !self.is_live_rcon() && !self.is_connecting_rcon()
    }

    pub fn save_inventory(&mut self) -> Result<(), String> {
        if !self.can_edit_inventory() {
            return Err(tr!("inventory-read-only"));
        }
        let game_dir = self
            .game_dir
            .as_ref()
            .ok_or_else(|| "Game directory not found".to_string())?;
        let path = game_dir
            .path()
            .join(crate::core::game_dir::INVENTORY_FILE_NAME);
        let expected = self
            .inventory_source
            .as_deref()
            .ok_or_else(|| tr!("inventory-read-only"))?;
        let saved = InventoryLoader::save_if_unchanged(&self.inventory, &path, expected)
            .map_err(|error| error.to_string())?;
        self.inventory_source = Some(saved);
        self.update_sorted_cache();
        Ok(())
    }

    pub fn save_config(&mut self) -> Result<(), String> {
        if self.is_live_rcon() || self.is_connecting_rcon() {
            return Err(tr!("readonly-rcon-message"));
        }
        let game_dir = self
            .game_dir
            .as_ref()
            .ok_or_else(|| "Game directory not found".to_string())?;
        let path = game_dir.path().join("csgo_gc").join("config.txt");
        let expected = self
            .config_source
            .as_deref()
            .ok_or_else(|| tr!("config-unavailable"))?;
        self.config_source = Some(ConfigLoader::save_if_unchanged(
            &self.config,
            &path,
            expected,
        )?);
        Ok(())
    }

    pub fn is_live_rcon(&self) -> bool {
        self.runtime_mode == RuntimeMode::LiveRcon
    }

    pub fn is_connecting_rcon(&self) -> bool {
        self.rcon_connect_receiver.is_some()
    }

    pub fn is_sending_rcon_command(&self) -> bool {
        self.rcon_command_receiver.is_some()
    }

    pub fn connect_rcon(&mut self) {
        if self.is_connecting_rcon() || self.is_live_rcon() {
            return;
        }

        self.settings.rcon.address = self.rcon_ui.address.clone();
        self.settings.rcon.port = self.rcon_ui.port;
        self.settings.rcon.password = self.rcon_ui.password.clone();
        self.record_result(self.settings.save(), "save settings");

        let address = self.rcon_ui.address.clone();
        let port = self.rcon_ui.port;
        let password = self.rcon_ui.password.clone();

        self.push_rcon_log(format!(
            "Connecting to {}:{}...",
            self.rcon_ui.address, self.rcon_ui.port
        ));

        let (tx, rx) = mpsc::channel();
        self.rcon_connect_receiver = Some(rx);
        let notify = self.worker_notify.clone();
        std::thread::spawn(move || {
            let _done = WorkerDone(notify);
            // A captured sender is dropped after every local in the closure, so
            // the guard would notify while the channel is still open and the
            // desktop would see `Empty` on a worker that already exited. Binding
            // it as a local declared after the guard makes it drop first.
            let sender = tx;
            let result = RconClient::connect(&address, port, &password, Duration::from_secs(3));
            let _ = sender.send(result);
        });
    }

    pub fn disconnect_rcon(&mut self) {
        self.rcon_connect_receiver = None;
        self.rcon_command_receiver = None;
        self.rcon_client = None;
        self.runtime_mode = RuntimeMode::OfflineEdit;
        self.rcon_ui.inventory_response = None;
        self.push_rcon_log("Disconnected. Offline editing is available.".to_string());
    }

    pub fn check_rcon_connect_result(&mut self) {
        let Some(receiver) = &self.rcon_connect_receiver else {
            return;
        };

        match receiver.try_recv() {
            Ok(Ok(client)) => {
                self.rcon_connect_receiver = None;
                self.rcon_client = Some(client);
                self.runtime_mode = RuntimeMode::LiveRcon;
                self.push_rcon_log("Connected. Offline files are now read-only.".to_string());
            }
            Ok(Err(e)) => {
                self.rcon_connect_receiver = None;
                self.rcon_client = None;
                self.runtime_mode = RuntimeMode::OfflineEdit;
                self.push_rcon_log(format!("Connect failed: {}", e));
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rcon_connect_receiver = None;
                self.rcon_client = None;
                self.runtime_mode = RuntimeMode::OfflineEdit;
                self.push_rcon_log("Connect failed: worker disconnected".to_string());
            }
        }
    }

    pub fn send_rcon_command(&mut self, command: &str) {
        self.send_rcon_request(command, None);
    }

    pub fn send_inventory_rcon(&mut self, request: InventoryCommand) {
        match request.command() {
            Ok(command) => self.send_rcon_request(&command, Some(request)),
            Err(error) => self.status_message = Some(error.to_string()),
        }
    }

    fn send_rcon_request(&mut self, command: &str, request: Option<InventoryCommand>) {
        let command = command.trim();
        if command.is_empty() {
            return;
        }

        if self.is_sending_rcon_command() {
            self.push_rcon_log("ERR RCON command already in progress".to_string());
            return;
        }

        let Some(mut client) = self.rcon_client.take() else {
            self.push_rcon_log("ERR RCON is not connected".to_string());
            return;
        };

        let command = command.to_string();
        self.push_rcon_log(format!("> {}", command));

        let (tx, rx) = mpsc::channel();
        self.rcon_command_receiver = Some(rx);
        let notify = self.worker_notify.clone();
        std::thread::spawn(move || {
            let _done = WorkerDone(notify);
            // Dropped before the guard notifies; see the connect worker.
            let sender = tx;
            let response = client.send_command(&command);
            let _ = sender.send((client, request, response));
        });
    }

    pub fn check_rcon_command_result(&mut self) {
        let Some(receiver) = &self.rcon_command_receiver else {
            return;
        };

        match receiver.try_recv() {
            Ok((client, request, response)) => {
                self.rcon_command_receiver = None;
                match response {
                    Ok(response) => {
                        self.rcon_client = Some(client);
                        if let Some(request) = request {
                            match request.parse_response(&response) {
                                Ok(parsed) => self.rcon_ui.inventory_response = Some(parsed),
                                Err(error) => {
                                    self.rcon_ui.inventory_response = None;
                                    self.status_message = Some(error.to_string());
                                }
                            }
                        }
                        self.rcon_ui.last_response = response.clone();
                        self.push_rcon_log(response);
                    }
                    Err(e) => {
                        self.rcon_ui.last_response = format!("ERR {}", e);
                        self.push_rcon_log(format!("ERR {}", e));
                        self.rcon_client = None;
                        self.runtime_mode = RuntimeMode::OfflineEdit;
                    }
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rcon_command_receiver = None;
                self.rcon_client = None;
                self.runtime_mode = RuntimeMode::OfflineEdit;
                self.push_rcon_log("ERR RCON command worker disconnected".to_string());
            }
        }
    }

    pub fn send_item_via_rcon(&mut self, item_id: u64) {
        let Some(item) = self.inventory.items.iter().find(|item| item.id == item_id) else {
            self.push_rcon_log(format!("ERR item {} not found", item_id));
            return;
        };

        match crate::rcon::commands::build_give_item_command(item, 1) {
            Ok(command) => self.send_rcon_command(&command),
            Err(e) => self.push_rcon_log(format!("ERR {}", e)),
        }
    }

    pub fn push_rcon_log(&mut self, message: String) {
        self.rcon_ui.log.push(message);
        if self.rcon_ui.log.len() > 200 {
            let excess = self.rcon_ui.log.len() - 200;
            self.rcon_ui.log.drain(0..excess);
        }
    }

    pub fn get_item_display_name(&self, item: &crate::inventory::Item) -> String {
        let item_id = item.id;
        if let Some(cached) = self.cached_item_display_names.borrow().get(&item_id) {
            return cached.clone();
        }
        let display_name = self.data_provider.get_item_full_name(item);
        self.cached_item_display_names
            .borrow_mut()
            .insert(item_id, display_name.clone());
        display_name
    }

    pub fn has_load_errors(&self) -> bool {
        !self.load_errors.is_empty()
    }

    pub fn get_load_errors(&self) -> &[String] {
        &self.load_errors
    }

    pub fn has_load_warnings(&self) -> bool {
        !self.load_warnings.is_empty()
    }

    pub fn get_load_warnings(&self) -> &[String] {
        &self.load_warnings
    }

    pub fn get_rarity_name(&self, rarity_id: u32) -> String {
        // Find rarity by value and translate its loc_key
        if let Some(rarity) = self
            .items_game
            .rarities
            .values()
            .find(|r| r.value == rarity_id)
        {
            let display_name = self
                .translations
                .get(&rarity.loc_key)
                .cloned()
                .unwrap_or_else(|| rarity.loc_key.clone());

            if let Some(weapon_key) = &rarity.loc_key_weapon {
                let weapon_name = self
                    .translations
                    .get(weapon_key)
                    .cloned()
                    .unwrap_or_else(|| weapon_key.clone());
                format!("{} | {}", display_name, weapon_name)
            } else {
                display_name
            }
        } else {
            format!("Unknown ({})", rarity_id)
        }
    }

    pub fn open_select_window(
        &mut self,
        purpose: SelectWindowPurpose,
        title: String,
        key_header: String,
        value_header: String,
        items: SelectWindowItems,
    ) {
        self.select_window_purpose = Some(purpose);
        self.select_window_title = title;
        self.select_window_key_header = key_header;
        self.select_window_value_header = value_header;
        self.select_window_items = items;
        self.select_window_search = String::new();
        self.select_window_open = true;
    }

    pub fn close_select_window(&mut self) {
        self.select_window_open = false;
        self.select_window_for_item = None;
        self.select_window_for_attr = None;
        self.select_window_purpose = None;
    }

    pub fn record_result<T, E: std::fmt::Display>(
        &mut self,
        result: Result<T, E>,
        action: &str,
    ) -> Option<T> {
        match result {
            Ok(value) => {
                self.status_message = None;
                Some(value)
            }
            Err(e) => {
                let message = format!("Failed to {}: {}", action, e);
                eprintln!("{}", message);
                self.status_message = Some(message);
                None
            }
        }
    }

    pub fn create_item_select_list(&self) -> SelectWindowItems {
        self.data_provider
            .create_item_select_list()
            .into_iter()
            .map(|(id, name)| (id, name, None))
            .collect()
    }

    pub fn create_weapon_select_list(&self) -> SelectWindowItems {
        let mut items: SelectWindowItems = self
            .items_game
            .items
            .iter()
            .filter(|(def_index, item)| {
                **def_index != 0
                    && item
                        .item_class
                        .as_deref()
                        .is_some_and(|class| class.starts_with("weapon_"))
            })
            .map(|(def_index, item)| {
                (
                    def_index.to_string(),
                    item.get_display_name(&self.translations),
                    None,
                )
            })
            .collect();
        items.sort_by_key(|(id, _, _)| id.parse::<u32>().unwrap_or(0));
        items
    }

    pub fn create_weapon_case_select_list(&self) -> SelectWindowItems {
        self.data_provider
            .create_weapon_case_select_list()
            .into_iter()
            .map(|(id, name)| (id, name, None))
            .collect()
    }

    pub fn get_associated_item_def_indexes(&self, def_index: u32) -> &[u32] {
        self.items_game.get_associated_item_def_indexes(def_index)
    }

    pub fn create_music_def_select_list(&self) -> SelectWindowItems {
        self.data_provider.create_music_def_select_list()
    }

    pub fn create_sticker_kit_select_list(&self) -> SelectWindowItems {
        self.data_provider.create_sticker_kit_select_list()
    }

    pub fn create_graffiti_tint_select_list(&self) -> SelectWindowItems {
        self.items_game.create_graffiti_tint_select_list()
    }

    pub fn create_missing_attribute_select_list(&self, item_id: u64) -> SelectWindowItems {
        let current_attributes = self
            .edit_item_states
            .get(&item_id)
            .map(|state| &state.attributes)
            .or_else(|| {
                self.inventory
                    .items
                    .iter()
                    .find(|item| item.id == item_id)
                    .map(|item| &item.attributes)
            });

        let Some(current_attributes) = current_attributes else {
            return Vec::new();
        };

        let mut items: SelectWindowItems = AVAILABLE_ATTRIBUTES
            .iter()
            .filter(|attr_id| {
                **attr_id != crate::inventory::ATTRIBUTE_CUSTOM_NAME
                    && !(270..=273).contains(*attr_id)
                    && !current_attributes.contains_key(attr_id)
            })
            .map(|attr_id| {
                let fluent_key = get_attribute_fluent_key(*attr_id);
                (attr_id.to_string(), tr!(&fluent_key).to_string(), None)
            })
            .collect();

        items.sort_by_key(|(id, _, _)| id.parse::<u32>().unwrap_or(0));
        items
    }

    pub fn create_skin_select_list_for_weapon(&self, weapon_id: u32) -> SelectWindowItems {
        self.data_provider
            .create_skin_select_list_for_weapon(weapon_id)
    }

    /// Every paint kit, for the cross-weapon picker option.
    pub fn create_all_paint_kit_select_list(&self) -> SelectWindowItems {
        self.data_provider.create_all_paint_kit_select_list()
    }

    pub fn create_all_skin_select_list(&self) -> SelectWindowItems {
        self.data_provider.create_all_skin_select_list()
    }

    pub fn get_skin_rarity(&self, weapon_id: u32, paint_index: u32) -> Option<u32> {
        self.data_provider.get_skin_rarity(weapon_id, paint_index)
    }

    pub fn load_online_data(&mut self) {
        if !self.is_loading_online {
            return;
        }

        // Already fetching, don't start again
        if self.online_data_receiver.is_some() {
            return;
        }

        self.start_fetch_online_data();
    }

    pub fn start_fetch_online_data(&mut self) {
        let mirror_prefix = self.settings.mirror_site.get_prefix().to_string();
        let language = self.current_language.clone();

        let (tx, rx) = mpsc::channel();
        self.online_data_receiver = Some(rx);

        let notify = self.worker_notify.clone();
        std::thread::spawn(move || {
            let _done = WorkerDone(notify);
            // Dropped before the guard notifies; see the connect worker.
            let sender = tx;
            let result =
                fetch_online_data_with_progress(&language, &mirror_prefix, |_msg: &str| {});

            match result {
                Ok(data) => match save_cached_data(&language, &data) {
                    Ok(timestamp) => {
                        let _ = sender.send(Ok((data, timestamp, language)));
                    }
                    Err(e) => {
                        let _ = sender.send(Err(e.to_string()));
                    }
                },
                Err(e) => {
                    let _ = sender.send(Err(e.to_string()));
                }
            }
        });
    }

    pub fn check_online_data_result(&mut self) {
        if let Some(ref receiver) = self.online_data_receiver {
            match receiver.try_recv() {
                Ok(Ok((data, timestamp, fetched_language))) => {
                    // Discard result if language changed during fetch
                    if fetched_language != self.current_language {
                        self.is_loading_online = false;
                        self.online_data_receiver = None;
                        return;
                    }
                    self.settings.last_online_update = Some(timestamp);
                    self.record_result(self.settings.save(), "save settings");
                    self.data_provider = DataProvider::Online {
                        data: Arc::new(data),
                        items_game: Arc::clone(&self.items_game),
                        translations: Arc::clone(&self.translations),
                    };
                    self.is_loading_online = false;
                    self.online_data_receiver = None;
                    self.cached_item_display_names.borrow_mut().clear();
                }
                Ok(Err(e)) => {
                    self.status_message = Some(e);
                    self.is_loading_online = false;
                    self.online_data_receiver = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.is_loading_online = false;
                    self.online_data_receiver = None;
                }
            }
        }
    }

    pub fn is_fetching_online_data(&self) -> bool {
        self.online_data_receiver.is_some()
    }

    pub fn request_manual_update(&mut self) {
        if self.is_fetching_online_data() {
            return;
        }
        self.is_loading_online = true;
        self.load_online_data();
    }

    pub fn get_cached_quality_names(&self) -> &[(u32, String)] {
        &self.cached_quality_names
    }

    pub fn get_cached_rarity_names(&self) -> &[(u32, String)] {
        &self.cached_rarity_names
    }

    pub fn get_sorted_inventory_indices(&self) -> &[usize] {
        &self.cached_sorted_inventory_indices
    }

    pub fn get_item_index(&self, item_id: u64) -> Option<usize> {
        self.cached_item_indices_by_id.get(&item_id).copied()
    }

    /// Lets integration tests populate the index caches after they assign
    /// `inventory.items` directly, without exposing the cache internals.
    /// Simulates the state after a partial load, where saving is refused.
    #[cfg(test)]
    pub fn block_writes_for_tests(&mut self) {
        self.inventory_source = None;
    }

    /// Marks the inventory as cleanly loaded so editing is allowed in tests.
    #[cfg(test)]
    pub fn set_inventory_snapshot_for_tests(&mut self, source: String) {
        self.inventory_source = Some(source);
    }

    #[cfg(test)]
    pub fn refresh_cache_for_tests(&mut self) {
        self.update_sorted_cache();
        self.refresh_display_metadata_cache();
    }

    fn update_sorted_cache(&mut self) {
        self.cached_sorted_inventory_indices = (0..self.inventory.items.len()).collect();
        self.cached_sorted_inventory_indices
            .sort_by_key(|&idx| std::cmp::Reverse(self.inventory.items[idx].id));
        self.cached_item_indices_by_id = self
            .inventory
            .items
            .iter()
            .enumerate()
            .map(|(idx, item)| (item.id, idx))
            .collect();
        self.cached_item_display_names.borrow_mut().clear();
    }

    fn refresh_display_metadata_cache(&mut self) {
        self.cached_quality_names = self
            .items_game
            .get_all_qualities_sorted()
            .into_iter()
            .map(|(value, key)| {
                let display_name = self.translations.get(&key).cloned().unwrap_or(key);
                (value, display_name)
            })
            .collect();

        self.cached_rarity_names = self
            .items_game
            .get_all_rarities_sorted()
            .into_iter()
            .map(|(value, _)| (value, self.get_rarity_name(value)))
            .collect();
    }
}

impl Default for CsgoInventoryEditor {
    fn default() -> Self {
        Self {
            inventory: Inventory::default(),
            items_game: Arc::new(ItemsGame::default()),
            translations: Arc::new(GameTranslation::default()),
            open_item_windows: Vec::new(),
            edit_item_states: HashMap::new(),
            select_window_open: false,
            select_window_purpose: None,
            select_window_items: Vec::new(),
            select_window_search: String::new(),
            select_window_title: String::new(),
            select_window_key_header: String::new(),
            select_window_value_header: String::new(),
            select_window_for_item: None,
            select_window_for_attr: None,
            current_language: "en-US".to_string(),
            game_dir: None,
            delete_confirm_item_id: None,
            selected_template: None,
            show_template_modal: false,
            settings: Settings::default(),
            data_provider: DataProvider::Local {
                items_game: Arc::new(ItemsGame::default()),
                translations: Arc::new(GameTranslation::default()),
            },
            is_loading_online: false,
            online_data_receiver: None,
            current_page: Page::default(),
            current_settings_page: SettingsPage::default(),
            runtime_mode: RuntimeMode::default(),
            rcon_ui: RconUiState::default(),
            rcon_client: None,
            rcon_connect_receiver: None,
            rcon_command_receiver: None,
            config: Config::default(),
            status_message: None,
            cached_quality_names: Vec::new(),
            cached_rarity_names: Vec::new(),
            cached_sorted_inventory_indices: Vec::new(),
            cached_item_indices_by_id: HashMap::new(),
            cached_item_display_names: RefCell::new(HashMap::new()),
            load_errors: Vec::new(),
            load_warnings: Vec::new(),
            inventory_source: None,
            config_source: None,
            worker_notify: None,
        }
    }
}

fn resolve_item_schema_path(game_root: &Path, config: &Config) -> PathBuf {
    let configured_path = config
        .passthrough
        .get("item_schema_path")
        .and_then(VdfValue::as_string)
        .unwrap_or("csgo/scripts/items/items_game.txt");
    let path = Path::new(configured_path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        game_root.join(path)
    }
}

/// Notifies the desktop when a background worker ends, including on unwind.
///
/// A worker that panics drops its result sender without sending anything. The
/// desktop only polls the result receivers after a `BackgroundReady` message,
/// so without this guard the UI would wait forever on a worker that died. The
/// guard runs on every exit path because it is dropped during unwinding too.
struct WorkerDone(Option<UnboundedSender<()>>);

impl Drop for WorkerDone {
    fn drop(&mut self) {
        if let Some(notify) = self.0.take() {
            let _ = notify.unbounded_send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blocks until the guard has notified, without joining the worker first.
    ///
    /// Joining before checking would only observe the end state, where every
    /// sender is closed regardless of the order the drops happened in. The
    /// notification is sent from `WorkerDone::drop`, so waiting for it and
    /// checking immediately afterwards observes the real ordering.
    fn wait_for_notification(events: &mut crate::ui::TestReceiver) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if events.try_recv().is_ok() {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "worker never sent a completion notification"
            );
            std::thread::yield_now();
        }
    }

    /// The order the workers rely on: the result sender must close before the
    /// guard notifies, otherwise the desktop wakes to an open-but-empty channel
    /// and never polls again.
    #[test]
    fn worker_notification_arrives_after_the_sender_closes() {
        let (tx, rx) = mpsc::channel::<u8>();
        let (notify, mut events) = crate::ui::test_channel();

        let worker = std::thread::spawn(move || {
            let _done = WorkerDone(Some(notify));
            // Same ordering as the real workers: the sender is bound as a local
            // declared after the guard, so it drops first. Binding it before the
            // guard, or leaving `tx` captured, makes the assertion below fail.
            let _sender = tx;
        });

        // Checked while the worker is still unwinding its environment, so the
        // channel state here reflects the drop order rather than the end state.
        wait_for_notification(&mut events);
        assert_eq!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected),
            "sender must drop before the notification"
        );
        worker.join().unwrap();
    }

    /// Sanity check: the probe must see the channel still open when the guard
    /// notifies if the sender outlives the guard.
    ///
    /// The sender is held in an outer scope and the guard in an inner one, so
    /// the guard notifies while the channel is still open. A second channel then
    /// holds the worker until the observer has checked, which keeps the result
    /// deterministic. A payload would prove nothing: `try_recv` returns buffered
    /// data even after the sender has dropped.
    #[test]
    fn a_sender_outliving_the_guard_is_observed_as_an_open_channel() {
        let (tx, rx) = mpsc::channel::<u8>();
        let (notify, mut events) = crate::ui::test_channel();
        let (release, released) = mpsc::channel::<()>();

        let worker = std::thread::spawn(move || {
            let _sender = tx;
            {
                let _done = WorkerDone(Some(notify));
            }
            // The guard has already notified and the sender is still alive, so
            // the desktop would read `Empty`. Wait for the observer to confirm.
            let _ = released.recv();
        });

        wait_for_notification(&mut events);
        assert_eq!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Empty),
            "a sender outliving the guard must leave the channel open when it notifies"
        );

        drop(release);
        worker.join().unwrap();
    }

    #[test]
    fn a_panicking_worker_still_notifies_and_closes_its_sender() {
        let (tx, rx) = mpsc::channel::<u8>();
        let (notify, mut events) = crate::ui::test_channel();

        let worker = std::thread::spawn(move || {
            let _done = WorkerDone(Some(notify));
            let _sender = tx;
            panic!("worker failed");
        });

        wait_for_notification(&mut events);
        assert_eq!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected),
            "a panicking worker must still close its sender before notifying"
        );
        assert!(worker.join().is_err(), "the worker should have panicked");
    }

    #[test]
    fn item_schema_path_defaults_to_the_gc_path() {
        let config = Config::default();
        assert_eq!(
            resolve_item_schema_path(Path::new("game"), &config),
            Path::new("game/csgo/scripts/items/items_game.txt")
        );
    }

    #[test]
    fn item_schema_path_uses_a_configured_relative_path() {
        let mut config = Config::default();
        config.passthrough.insert(
            "item_schema_path".into(),
            VdfValue::String("custom/items_game.txt".into()),
        );
        assert_eq!(
            resolve_item_schema_path(Path::new("game"), &config),
            Path::new("game/custom/items_game.txt")
        );
    }

    #[test]
    fn item_schema_path_keeps_a_configured_absolute_path() {
        let mut config = Config::default();
        let configured_path = std::env::temp_dir().join("custom-items_game.txt");
        config.passthrough.insert(
            "item_schema_path".into(),
            VdfValue::String(configured_path.to_string_lossy().into_owned()),
        );
        assert_eq!(
            resolve_item_schema_path(Path::new("game"), &config),
            configured_path
        );
    }
}

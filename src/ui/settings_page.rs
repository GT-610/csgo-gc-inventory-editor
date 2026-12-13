use crate::app::{CsgoInventoryEditor, SettingsPage};
use crate::settings::{MirrorSite, Theme};
use crate::tr;
use iced::widget::{
    button, checkbox, column, container, pick_list, row, rule, scrollable, text, text_input,
};
use iced::{Alignment, Element, Fill};
use std::fmt;
use std::process::Command;

#[derive(Debug, Clone)]
pub enum SettingsMessage {
    Navigate(SettingsPage),
    ConfigNumber(NumberField, String),
    ConfigToggle(ToggleField, bool),
    BindAddress(String),
    Password(PasswordEdit),
    SaveConfig,
    Language(Language),
    Theme(Theme),
    Mirror(MirrorSite),
    AllowCrossWeaponPaintKits(bool),
    UpdateOnline,
    OpenRepository,
}

#[derive(Clone)]
pub struct PasswordEdit(String);

impl fmt::Debug for PasswordEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PasswordEdit(..)")
    }
}

#[derive(Debug, Clone, Copy)]
pub enum NumberField {
    AppId,
    CompetitiveRank,
    CompetitiveWins,
    WingmanRank,
    WingmanWins,
    DangerZoneRank,
    DangerZoneWins,
    CommendFriendly,
    CommendTeaching,
    CommendLeader,
    PlayerLevel,
    PlayerXp,
    RconPort,
    LogOutput,
}

#[derive(Debug, Clone, Copy)]
pub enum ToggleField {
    VacBanned,
    DestroyUsedItems,
    ShowGcServersOnly,
    RconEnabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    SimplifiedChinese,
}

impl Language {
    fn code(self) -> &'static str {
        match self {
            Self::English => "en-US",
            Self::SimplifiedChinese => "zh-Hans",
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::English => "English",
            Self::SimplifiedChinese => "简体中文",
        })
    }
}

pub fn view<'a>(
    state: &'a CsgoInventoryEditor,
    form: &'a SettingsForm,
) -> Element<'a, SettingsMessage> {
    let tabs = row([
        tab(state, SettingsPage::Config, "config-title"),
        tab(state, SettingsPage::Settings, "settings-title"),
        tab(state, SettingsPage::About, "about-title"),
    ])
    .spacing(8);
    let content = match state.current_settings_page {
        SettingsPage::Config => config_view(state, form),
        SettingsPage::Settings => settings_view(state),
        SettingsPage::About => about_view(),
    };

    column![tabs, rule::horizontal(1), content]
        .spacing(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn tab(
    state: &CsgoInventoryEditor,
    page: SettingsPage,
    key: &str,
) -> Element<'static, SettingsMessage> {
    button(text(tr!(key)))
        .style(if state.current_settings_page == page {
            button::primary
        } else {
            button::secondary
        })
        .on_press(SettingsMessage::Navigate(page))
        .into()
}

fn config_editable(state: &CsgoInventoryEditor) -> bool {
    state.config.loaded_from_file && !state.is_live_rcon() && !state.is_connecting_rcon()
}

/// View-local state for the config form.
///
/// The port needs a draft: `65536` cannot be stored in a `u16`, and silently
/// keeping the previous value would let Save report success for a port the user
/// never entered. Keeping the raw text here lets the field show what was typed
/// and block Save until it parses.
#[derive(Default)]
pub struct SettingsForm {
    port_draft: Option<String>,
}

impl SettingsForm {
    /// The port text to show: the user's draft while it is invalid, else the
    /// committed value.
    fn port_text(&self, state: &CsgoInventoryEditor) -> String {
        match &self.port_draft {
            Some(draft) => draft.clone(),
            None => u32::from(state.config.rcon_port).to_string(),
        }
    }

    fn port_is_invalid(&self) -> bool {
        self.port_draft.is_some()
    }
}

/// Clears a stale "saved" confirmation once the form no longer matches disk.
fn clear_saved_confirmation(state: &mut CsgoInventoryEditor) {
    if state.status_message.as_deref() == Some(tr!("config-saved").as_str()) {
        state.status_message = None;
    }
}

pub fn update(state: &mut CsgoInventoryEditor, form: &mut SettingsForm, msg: SettingsMessage) {
    match msg {
        SettingsMessage::Navigate(page) => state.current_settings_page = page,
        SettingsMessage::Language(language) => {
            if language.code() != state.current_language {
                state.switch_language(language.code());
            }
        }
        SettingsMessage::Theme(theme) => {
            state.settings.theme = theme;
            state.record_result(state.settings.save(), "save settings");
        }
        SettingsMessage::Mirror(site) => {
            state.settings.mirror_site = site;
            state.record_result(state.settings.save(), "save settings");
        }
        SettingsMessage::AllowCrossWeaponPaintKits(value) => {
            state.settings.allow_cross_weapon_paint_kits = value;
            state.record_result(state.settings.save(), "save settings");
        }
        SettingsMessage::UpdateOnline if !state.is_loading_online => state.request_manual_update(),
        SettingsMessage::OpenRepository => {
            state.record_result(open_repository(), "open repository");
        }
        SettingsMessage::SaveConfig if config_editable(state) => {
            if form.port_is_invalid() || state.config.rcon_port == 0 {
                state.status_message = Some(tr!("config-rcon-port-invalid"));
                return;
            }
            let result = state.save_config();
            if state.record_result(result, "save config").is_some() {
                state.status_message = Some(tr!("config-saved"));
            }
        }
        SettingsMessage::ConfigNumber(field, value) if config_editable(state) => {
            clear_saved_confirmation(state);
            if matches!(field, NumberField::RconPort) {
                // Keep the raw text and only commit a port that fits.
                form.port_draft = match value.trim().parse::<u16>() {
                    Ok(port) if port > 0 => {
                        state.config.rcon_port = port;
                        state.config.touch_rcon("port");
                        None
                    }
                    _ => Some(value),
                };
                return;
            }
            let value = if value.is_empty() {
                0
            } else if let Ok(value) = value.parse::<u32>() {
                value
            } else {
                return;
            };
            let config = &mut state.config;
            // Editing a key marks it present: it may have been omitted from the
            // file, and the save path only rewrites keys that are present.
            match field {
                NumberField::AppId => {
                    config.appid_override = value;
                    config.touch("appid_override");
                }
                NumberField::CompetitiveRank => {
                    config.competitive_rank = value;
                    config.touch_rank("competitive_rank");
                }
                NumberField::CompetitiveWins => {
                    config.competitive_wins = value;
                    config.touch_rank("competitive_wins");
                }
                NumberField::WingmanRank => {
                    config.wingman_rank = value;
                    config.touch_rank("wingman_rank");
                }
                NumberField::WingmanWins => {
                    config.wingman_wins = value;
                    config.touch_rank("wingman_wins");
                }
                NumberField::DangerZoneRank => {
                    config.dangerzone_rank = value;
                    config.touch_rank("dangerzone_rank");
                }
                NumberField::DangerZoneWins => {
                    config.dangerzone_wins = value;
                    config.touch_rank("dangerzone_wins");
                }
                NumberField::CommendFriendly => {
                    config.cmd_friendly = value;
                    config.touch("cmd_friendly");
                }
                NumberField::CommendTeaching => {
                    config.cmd_teaching = value;
                    config.touch("cmd_teaching");
                }
                NumberField::CommendLeader => {
                    config.cmd_leader = value;
                    config.touch("cmd_leader");
                }
                NumberField::PlayerLevel => {
                    config.player_level = value;
                    config.touch("player_level");
                }
                NumberField::PlayerXp => {
                    config.player_cur_xp = value;
                    config.touch("player_cur_xp");
                }
                NumberField::RconPort => unreachable!("handled above"),
                NumberField::LogOutput if value <= 2 => {
                    config.log_output = value;
                    config.touch("log_output");
                }
                NumberField::LogOutput => {}
            }
        }
        SettingsMessage::ConfigToggle(field, value) if config_editable(state) => {
            clear_saved_confirmation(state);
            let config = &mut state.config;
            match field {
                ToggleField::VacBanned => {
                    config.vac_banned = value;
                    config.touch("vac_banned");
                }
                ToggleField::DestroyUsedItems => {
                    config.destroy_used_items = value;
                    config.touch("destroy_used_items");
                }
                ToggleField::ShowGcServersOnly => {
                    config.show_csgo_gc_servers_only = value;
                    config.touch("show_csgo_gc_servers_only");
                }
                ToggleField::RconEnabled => {
                    config.rcon_enabled = value;
                    config.touch_rcon("enabled");
                }
            }
        }
        SettingsMessage::BindAddress(value) if config_editable(state) => {
            clear_saved_confirmation(state);
            state.config.rcon_bind_address = value;
            state.config.touch_rcon("bind_address");
        }
        SettingsMessage::Password(value) if config_editable(state) => {
            clear_saved_confirmation(state);
            state.config.rcon_password = value.0;
            state.config.touch_rcon("password");
        }
        _ => {}
    }
}

fn config_view<'a>(
    state: &'a CsgoInventoryEditor,
    form: &'a SettingsForm,
) -> Element<'a, SettingsMessage> {
    let config = &state.config;
    let editable = config_editable(state);
    let number = |key, value, field| numeric_input(key, value, field, editable);
    let toggle = |key, value, field| {
        checkbox(value).label(tr!(key)).on_toggle_maybe(
            editable.then_some(move |value| SettingsMessage::ConfigToggle(field, value)),
        )
    };

    let fields =
        column![
            number("appid-override", config.appid_override, NumberField::AppId),
            number(
                "competitive-rank",
                config.competitive_rank,
                NumberField::CompetitiveRank
            ),
            number(
                "competitive-wins",
                config.competitive_wins,
                NumberField::CompetitiveWins
            ),
            number(
                "wingman-rank",
                config.wingman_rank,
                NumberField::WingmanRank
            ),
            number(
                "wingman-wins",
                config.wingman_wins,
                NumberField::WingmanWins
            ),
            number(
                "dangerzone-rank",
                config.dangerzone_rank,
                NumberField::DangerZoneRank
            ),
            number(
                "dangerzone-wins",
                config.dangerzone_wins,
                NumberField::DangerZoneWins
            ),
            toggle("vac-banned", config.vac_banned, ToggleField::VacBanned),
            number(
                "cmd-friendly",
                config.cmd_friendly,
                NumberField::CommendFriendly
            ),
            number(
                "cmd-teaching",
                config.cmd_teaching,
                NumberField::CommendTeaching
            ),
            number("cmd-leader", config.cmd_leader, NumberField::CommendLeader),
            number(
                "player-level",
                config.player_level,
                NumberField::PlayerLevel
            ),
            number("player-cur-xp", config.player_cur_xp, NumberField::PlayerXp),
            toggle(
                "destroy-used-items",
                config.destroy_used_items,
                ToggleField::DestroyUsedItems
            ),
            toggle(
                "show-csgo-gc-servers-only",
                config.show_csgo_gc_servers_only,
                ToggleField::ShowGcServersOnly
            ),
            rule::horizontal(1),
            text(tr!("config-rcon-title")).size(20),
            toggle(
                "config-rcon-enabled",
                config.rcon_enabled,
                ToggleField::RconEnabled
            ),
            form_row(
                "config-rcon-bind-address",
                text_input("", &config.rcon_bind_address)
                    .on_input_maybe(editable.then_some(SettingsMessage::BindAddress))
                    .into(),
            ),
            form_row(
                "config-rcon-port",
                text_input("1–65535", &form.port_text(state))
                    .on_input_maybe(editable.then_some(|value| SettingsMessage::ConfigNumber(
                        NumberField::RconPort,
                        value
                    )),)
                    .into(),
            ),
            form_row(
                "config-rcon-password",
                text_input("", &config.rcon_password)
                    .secure(true)
                    .on_input_maybe(
                        editable.then_some(|value| SettingsMessage::Password(PasswordEdit(value)))
                    )
                    .into(),
            ),
            text(tr!("config-rcon-password-note")),
            number(
                "config-log-output",
                config.log_output,
                NumberField::LogOutput
            ),
            text(tr!("config-rcon-restart-note")),
        ]
        .spacing(9)
        .padding([4, 16])
        .max_width(700);

    let mut page = column![].spacing(12).height(Fill);
    if state.is_live_rcon() {
        page = page.push(text(tr!("readonly-rcon-message")));
    }
    if !config.loaded_from_file {
        page = page.push(text(tr!("config-unavailable")));
    }
    if editable && (config.rcon_port == 0 || form.port_is_invalid()) {
        page = page.push(text(tr!("config-rcon-port-invalid")));
    }
    page.push(scrollable(fields).height(Fill))
        .push(
            button(text(tr!("save-config"))).on_press_maybe(
                (editable && config.rcon_port != 0 && !form.port_is_invalid())
                    .then_some(SettingsMessage::SaveConfig),
            ),
        )
        .into()
}

fn numeric_input(
    key: &str,
    value: u32,
    field: NumberField,
    editable: bool,
) -> Element<'static, SettingsMessage> {
    let placeholder = if matches!(field, NumberField::RconPort) {
        "1–65535"
    } else {
        "0"
    };
    let value = if value == 0 {
        String::new()
    } else {
        value.to_string()
    };
    form_row(
        key,
        text_input(placeholder, &value)
            .on_input_maybe(
                editable.then_some(move |value| SettingsMessage::ConfigNumber(field, value)),
            )
            .into(),
    )
}

fn form_row<'a>(key: &str, control: Element<'a, SettingsMessage>) -> Element<'a, SettingsMessage> {
    row![text(tr!(key)).width(240), control]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

#[derive(Clone, Copy, PartialEq)]
struct ThemeChoice(Theme);

impl fmt::Display for ThemeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&match self.0 {
            Theme::Light => tr!("theme-light"),
            Theme::Dark => tr!("theme-dark"),
            Theme::System => tr!("theme-system"),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct MirrorChoice(MirrorSite);

impl fmt::Display for MirrorChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == MirrorSite::None {
            f.write_str(&tr!("settings-mirror-direct"))
        } else {
            f.write_str(self.0.display_name())
        }
    }
}

fn settings_view(state: &CsgoInventoryEditor) -> Element<'_, SettingsMessage> {
    let language = if state.current_language == Language::SimplifiedChinese.code() {
        Language::SimplifiedChinese
    } else {
        Language::English
    };
    let last_update = state
        .settings
        .last_online_update
        .clone()
        .unwrap_or_else(|| tr!("settings-never-updated"));
    let mut update_controls = row![
        button(text(tr!("settings-update-now")))
            .on_press_maybe((!state.is_loading_online).then_some(SettingsMessage::UpdateOnline),)
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if state.is_fetching_online_data() {
        update_controls = update_controls.push(text(tr!("settings-updating")));
    }

    scrollable(
        column![
            form_row(
                "language-label",
                pick_list(
                    [Language::English, Language::SimplifiedChinese],
                    Some(language),
                    SettingsMessage::Language,
                )
                .into(),
            ),
            form_row(
                "settings-theme",
                pick_list(
                    [Theme::Light, Theme::Dark, Theme::System].map(ThemeChoice),
                    Some(ThemeChoice(state.settings.theme)),
                    |choice| SettingsMessage::Theme(choice.0),
                )
                .into(),
            ),
            rule::horizontal(1),
            text(tr!("settings-online-data")).size(20),
            form_row(
                "settings-mirror-site",
                pick_list(
                    MirrorSite::all()
                        .iter()
                        .copied()
                        .map(MirrorChoice)
                        .collect::<Vec<_>>(),
                    Some(MirrorChoice(state.settings.mirror_site)),
                    |choice| SettingsMessage::Mirror(choice.0),
                )
                .into(),
            ),
            form_row("settings-last-update", text(last_update).into()),
            update_controls,
            rule::horizontal(1),
            text(tr!("settings-skin-picker")).size(20),
            checkbox(state.settings.allow_cross_weapon_paint_kits)
                .label(tr!("settings-allow-cross-weapon-paint-kits"))
                .on_toggle(SettingsMessage::AllowCrossWeaponPaintKits),
            text(tr!("settings-cross-weapon-paint-kit-note")).width(Fill),
        ]
        .spacing(12)
        .padding([4, 16])
        .max_width(700),
    )
    .into()
}

fn about_view() -> Element<'static, SettingsMessage> {
    container(
        column![
            text("CSGO-GC Editor").size(28),
            text(format!(
                "v{} · {}",
                env!("CARGO_PKG_VERSION"),
                tr!("about-rolling-release")
            )),
            text(format!("{} GT610", tr!("author").trim_end())),
            button(text(tr!("github-repository"))).on_press(SettingsMessage::OpenRepository),
        ]
        .spacing(12)
        .align_x(Alignment::Center),
    )
    .center_x(Fill)
    .padding(32)
    .into()
}

fn open_repository() -> std::io::Result<()> {
    const REPOSITORY: &str = "https://github.com/GT-610/csgo-gc-inventory-editor";
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = Command::new("xdg-open");

    command.arg(REPOSITORY).spawn().map(|_| ())
}

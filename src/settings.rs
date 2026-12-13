use crate::core::game_dir::editor_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

fn get_settings_file() -> PathBuf {
    editor_dir().join("settings.json")
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum MirrorSite {
    #[default]
    None,
    GhLlkk,
    CdnGhProxy,
    GhProxyCom,
    GhfastTop,
}

impl MirrorSite {
    pub fn get_prefix(&self) -> &'static str {
        match self {
            MirrorSite::None => "",
            MirrorSite::GhLlkk => "https://gh.llkk.cc/",
            MirrorSite::CdnGhProxy => "https://cdn.gh-proxy.org/",
            MirrorSite::GhProxyCom => "https://gh-proxy.com/",
            MirrorSite::GhfastTop => "https://ghfast.top/",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            MirrorSite::None => "None (Direct)",
            MirrorSite::GhLlkk => "gh.llkk.cc",
            MirrorSite::CdnGhProxy => "cdn.gh-proxy.org",
            MirrorSite::GhProxyCom => "gh-proxy.com",
            MirrorSite::GhfastTop => "ghfast.top",
        }
    }

    pub fn all() -> &'static [MirrorSite] {
        &[
            MirrorSite::None,
            MirrorSite::GhLlkk,
            MirrorSite::CdnGhProxy,
            MirrorSite::GhProxyCom,
            MirrorSite::GhfastTop,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub language: String,
    pub theme: Theme,
    #[serde(default)]
    pub mirror_site: MirrorSite,
    /// Offer every paint kit in the skin picker instead of only the ones the
    /// online catalog lists for the selected weapon. Cross-weapon skins have no
    /// matching texture layout, so the game renders them scrambled; csgo_gc
    /// accepts them either way, which is why this is an editor preference and
    /// not a `config.txt` key.
    #[serde(default)]
    pub allow_cross_weapon_paint_kits: bool,
    #[serde(default)]
    pub last_online_update: Option<String>,
    #[serde(default)]
    pub rcon: RconClientSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RconClientSettings {
    pub address: String,
    pub port: u16,
    pub password: String,
}

impl Default for RconClientSettings {
    fn default() -> Self {
        Self {
            address: "127.0.0.1".to_string(),
            port: 37016,
            password: String::new(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "en-US".to_string(),
            theme: Theme::default(),
            mirror_site: MirrorSite::default(),
            allow_cross_weapon_paint_kits: false,
            last_online_update: None,
            rcon: RconClientSettings::default(),
        }
    }
}

impl Settings {
    pub fn load() -> Result<Self, String> {
        let settings_file = get_settings_file();
        if !settings_file.exists() {
            return Ok(Self::default());
        }

        let content = fs::read_to_string(&settings_file)
            .map_err(|e| format!("Failed to read settings file: {}", e))?;

        serde_json::from_str(&content).map_err(|e| format!("Failed to parse settings: {}", e))
    }

    pub fn save(&self) -> Result<(), String> {
        let settings_file = get_settings_file();

        // Create parent directories if they don't exist
        if let Some(parent) = settings_file.parent()
            && !parent.exists()
        {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create settings directory: {}", e))?;
        }

        let content = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize settings: {}", e))?;

        fs::write(&settings_file, content)
            .map_err(|e| format!("Failed to write settings file: {}", e))?;

        Ok(())
    }

    pub fn set_language(&mut self, language: String) {
        self.language = language;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_saved_before_the_paint_kit_switch_still_load_with_it_off() {
        let previous = r#"{
            "language": "en-US",
            "theme": "Dark",
            "mirror_site": "None",
            "last_online_update": null,
            "rcon": { "address": "127.0.0.1", "port": 37016, "password": "" }
        }"#;
        let settings: Settings = serde_json::from_str(previous).expect("previous settings parse");
        assert!(
            !settings.allow_cross_weapon_paint_kits,
            "an upgraded install must keep the weapon-scoped picker"
        );
    }
}

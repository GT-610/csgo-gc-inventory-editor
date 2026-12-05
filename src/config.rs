use crate::inventory::vdf::{VdfParser, VdfValue};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Root keys `Config` models. Everything else is preserved in `Config::passthrough`.
const MODELLED_CONFIG_KEYS: &[&str] = &[
    "appid_override",
    "ranks",
    "vac_banned",
    "cmd_friendly",
    "cmd_teaching",
    "cmd_leader",
    "player_level",
    "player_cur_xp",
    "rarity_weights",
    "destroy_used_items",
    "show_csgo_gc_servers_only",
    "rcon",
    "log_output",
];

/// Rarity weights csgo_gc falls back to when `rarity_weights` is absent
/// (`GCConfig::m_rarityWeights` in config.h).
const DEFAULT_RARITY_WEIGHTS: [(u32, &str); 7] = [
    (1, "10000000"),
    (2, "2000000"),
    (3, "400000"),
    (4, "80000"),
    (5, "16000"),
    (6, "3200"),
    (99, "1280"),
];

#[derive(Debug, Clone)]
pub struct Config {
    pub appid_override: u32,
    pub competitive_rank: u32,
    pub competitive_wins: u32,
    pub wingman_rank: u32,
    pub wingman_wins: u32,
    pub dangerzone_rank: u32,
    pub dangerzone_wins: u32,
    pub vac_banned: bool,
    pub cmd_friendly: u32,
    pub cmd_teaching: u32,
    pub cmd_leader: u32,
    pub player_level: u32,
    pub player_cur_xp: u32,
    pub destroy_used_items: bool,
    pub show_csgo_gc_servers_only: bool,
    pub rcon_enabled: bool,
    pub rcon_bind_address: String,
    pub rcon_port: u16,
    pub rcon_password: String,
    pub log_output: u32,
    /// Rarity weights as read from disk, or csgo_gc's defaults when the file has
    /// no `rarity_weights` block. `None` means "never written" so that saving
    /// cannot replace a user's custom weights with the built-in table.
    pub rarity_weights: Option<BTreeMap<u32, String>>,
    /// True once the file on disk was parsed. A config that never loaded must
    /// not be saved, or placeholder defaults would overwrite the real file.
    pub loaded_from_file: bool,
    /// Root keys this build does not model, preserved verbatim. Dropping them
    /// silently resets `prime_status`, `item_schema_path`, `overwatch_enabled`,
    /// `allow_unsigned_panorama`, `mm_probe`, `music_kit_stattrak`,
    /// `watch_passthrough` and `gcmm`.
    pub passthrough: BTreeMap<String, VdfValue>,
}

impl Default for Config {
    /// Placeholder values used only to render an empty form. Saving a `Config`
    /// built this way is refused by `ConfigLoader::save`.
    fn default() -> Self {
        Self {
            appid_override: 4465480,
            competitive_rank: 0,
            competitive_wins: 0,
            wingman_rank: 0,
            wingman_wins: 0,
            dangerzone_rank: 0,
            dangerzone_wins: 0,
            vac_banned: false,
            cmd_friendly: 0,
            cmd_teaching: 0,
            cmd_leader: 0,
            player_level: 0,
            player_cur_xp: 0,
            destroy_used_items: true,
            show_csgo_gc_servers_only: true,
            rcon_enabled: false,
            rcon_bind_address: "127.0.0.1".to_string(),
            rcon_port: 37016,
            rcon_password: String::new(),
            log_output: 1,
            rarity_weights: None,
            loaded_from_file: false,
            passthrough: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Rarity weights to display: the file's own table, else csgo_gc's defaults.
    pub fn rarity_weights_or_default(&self) -> BTreeMap<u32, String> {
        self.rarity_weights.clone().unwrap_or_else(|| {
            DEFAULT_RARITY_WEIGHTS
                .iter()
                .map(|(rarity, weight)| (*rarity, (*weight).to_string()))
                .collect()
        })
    }
}

pub struct ConfigLoader;

impl ConfigLoader {
    pub fn load(path: &Path) -> Result<Config, String> {
        let content =
            fs::read_to_string(path).map_err(|e| format!("Failed to read config file: {}", e))?;

        let vdf = VdfParser::parse(&content)
            .map_err(|e| format!("Failed to parse config file: {}", e))?;

        let mut config = Config {
            loaded_from_file: true,
            ..Config::default()
        };

        if let Some(VdfValue::String(s)) = vdf.get("appid_override") {
            config.appid_override = s.parse().unwrap_or(config.appid_override);
        }
        if let Some(VdfValue::Object(ranks)) = vdf.get("ranks") {
            if let Some(VdfValue::String(s)) = ranks.get("competitive_rank") {
                config.competitive_rank = s.parse().unwrap_or(config.competitive_rank);
            }
            if let Some(VdfValue::String(s)) = ranks.get("competitive_wins") {
                config.competitive_wins = s.parse().unwrap_or(config.competitive_wins);
            }
            if let Some(VdfValue::String(s)) = ranks.get("wingman_rank") {
                config.wingman_rank = s.parse().unwrap_or(config.wingman_rank);
            }
            if let Some(VdfValue::String(s)) = ranks.get("wingman_wins") {
                config.wingman_wins = s.parse().unwrap_or(config.wingman_wins);
            }
            if let Some(VdfValue::String(s)) = ranks.get("dangerzone_rank") {
                config.dangerzone_rank = s.parse().unwrap_or(config.dangerzone_rank);
            }
            if let Some(VdfValue::String(s)) = ranks.get("dangerzone_wins") {
                config.dangerzone_wins = s.parse().unwrap_or(config.dangerzone_wins);
            }
        }

        if let Some(VdfValue::String(s)) = vdf.get("vac_banned") {
            config.vac_banned = s == "1";
        }
        if let Some(VdfValue::String(s)) = vdf.get("cmd_friendly") {
            config.cmd_friendly = s.parse().unwrap_or(config.cmd_friendly);
        }
        if let Some(VdfValue::String(s)) = vdf.get("cmd_teaching") {
            config.cmd_teaching = s.parse().unwrap_or(config.cmd_teaching);
        }
        if let Some(VdfValue::String(s)) = vdf.get("cmd_leader") {
            config.cmd_leader = s.parse().unwrap_or(config.cmd_leader);
        }
        if let Some(VdfValue::String(s)) = vdf.get("player_level") {
            config.player_level = s.parse().unwrap_or(config.player_level);
        }
        if let Some(VdfValue::String(s)) = vdf.get("player_cur_xp") {
            config.player_cur_xp = s.parse().unwrap_or(config.player_cur_xp);
        }
        if let Some(VdfValue::String(s)) = vdf.get("destroy_used_items") {
            config.destroy_used_items = s == "1";
        }
        if let Some(VdfValue::String(s)) = vdf.get("show_csgo_gc_servers_only") {
            config.show_csgo_gc_servers_only = s == "1";
        }
        if let Some(VdfValue::Object(rcon)) = vdf.get("rcon") {
            if let Some(VdfValue::String(s)) = rcon.get("enabled") {
                config.rcon_enabled = s == "1";
            }
            if let Some(VdfValue::String(s)) = rcon.get("bind_address") {
                config.rcon_bind_address = s.clone();
            }
            if let Some(VdfValue::String(s)) = rcon.get("port") {
                config.rcon_port = s.parse().unwrap_or(config.rcon_port);
            }
            if let Some(VdfValue::String(s)) = rcon.get("password") {
                config.rcon_password = s.clone();
            }
        }
        if let Some(VdfValue::String(s)) = vdf.get("log_output") {
            config.log_output = s.parse().unwrap_or(config.log_output);
        }
        if let Some(VdfValue::Object(weights)) = vdf.get("rarity_weights") {
            let mut parsed = BTreeMap::new();
            for (key, value) in weights {
                if let (Ok(rarity), Some(weight)) = (key.parse::<u32>(), value.as_string()) {
                    parsed.insert(rarity, weight.to_string());
                }
            }
            if !parsed.is_empty() {
                config.rarity_weights = Some(parsed);
            }
        }

        config.passthrough = vdf
            .iter()
            .filter(|(key, _)| !MODELLED_CONFIG_KEYS.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();

        Ok(config)
    }

    pub fn save(config: &Config, path: &Path) -> Result<(), String> {
        if !config.loaded_from_file {
            return Err(
                "Refusing to write config.txt: no configuration was read from disk, so saving \
                 would replace the existing file with placeholder values"
                    .to_string(),
            );
        }

        let mut ranks = BTreeMap::new();
        ranks.insert(
            "competitive_rank".to_string(),
            VdfValue::String(config.competitive_rank.to_string()),
        );
        ranks.insert(
            "competitive_wins".to_string(),
            VdfValue::String(config.competitive_wins.to_string()),
        );
        ranks.insert(
            "wingman_rank".to_string(),
            VdfValue::String(config.wingman_rank.to_string()),
        );
        ranks.insert(
            "wingman_wins".to_string(),
            VdfValue::String(config.wingman_wins.to_string()),
        );
        ranks.insert(
            "dangerzone_rank".to_string(),
            VdfValue::String(config.dangerzone_rank.to_string()),
        );
        ranks.insert(
            "dangerzone_wins".to_string(),
            VdfValue::String(config.dangerzone_wins.to_string()),
        );

        // Preserved keys first; the modelled keys below overwrite on collision.
        let mut root: BTreeMap<String, VdfValue> = config.passthrough.clone();

        root.insert(
            "appid_override".to_string(),
            VdfValue::String(config.appid_override.to_string()),
        );
        root.insert(
            "ranks".to_string(),
            VdfValue::Object(ranks.into_iter().collect()),
        );
        root.insert(
            "vac_banned".to_string(),
            VdfValue::String(bool_str(config.vac_banned)),
        );
        root.insert(
            "cmd_friendly".to_string(),
            VdfValue::String(config.cmd_friendly.to_string()),
        );
        root.insert(
            "cmd_teaching".to_string(),
            VdfValue::String(config.cmd_teaching.to_string()),
        );
        root.insert(
            "cmd_leader".to_string(),
            VdfValue::String(config.cmd_leader.to_string()),
        );
        root.insert(
            "player_level".to_string(),
            VdfValue::String(config.player_level.to_string()),
        );
        root.insert(
            "player_cur_xp".to_string(),
            VdfValue::String(config.player_cur_xp.to_string()),
        );
        root.insert(
            "destroy_used_items".to_string(),
            VdfValue::String(bool_str(config.destroy_used_items)),
        );
        root.insert(
            "show_csgo_gc_servers_only".to_string(),
            VdfValue::String(bool_str(config.show_csgo_gc_servers_only)),
        );

        // Only write weights the user actually has. A config that never read a
        // `rarity_weights` block leaves csgo_gc's own defaults in place.
        if let Some(weights) = &config.rarity_weights {
            let mut rarity_weights = BTreeMap::new();
            for (rarity, weight) in weights {
                rarity_weights.insert(rarity.to_string(), VdfValue::String(weight.clone()));
            }
            root.insert(
                "rarity_weights".to_string(),
                VdfValue::Object(rarity_weights.into_iter().collect()),
            );
        }

        let mut rcon = BTreeMap::new();
        rcon.insert(
            "enabled".to_string(),
            VdfValue::String(bool_str(config.rcon_enabled)),
        );
        rcon.insert(
            "bind_address".to_string(),
            VdfValue::String(config.rcon_bind_address.clone()),
        );
        rcon.insert(
            "port".to_string(),
            VdfValue::String(config.rcon_port.to_string()),
        );
        rcon.insert(
            "password".to_string(),
            VdfValue::String(config.rcon_password.clone()),
        );
        root.insert(
            "rcon".to_string(),
            VdfValue::Object(rcon.into_iter().collect()),
        );
        root.insert(
            "log_output".to_string(),
            VdfValue::String(config.log_output.to_string()),
        );

        let content = VdfParser::to_string(&VdfValue::Object(root.into_iter().collect()));

        fs::write(path, content).map_err(|e| format!("Failed to write config file: {}", e))?;

        Ok(())
    }
}

fn bool_str(value: bool) -> String {
    if value { "1" } else { "0" }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `KeyValue::WriteToFile(f, 0)` does not emit the root key's own name, so
    /// the keys sit at the file root without a `"config"` wrapper.
    const FULL_CONFIG: &str = r#"
"appid_override"        "730"
"ranks"
{
    "competitive_rank"  "18"
    "competitive_wins"  "666"
    "wingman_rank"      "10"
    "wingman_wins"      "77"
    "dangerzone_rank"   "15"
    "dangerzone_wins"   "888"
}
"vac_banned"                    "0"
"cmd_friendly"                  "111"
"cmd_teaching"                  "222"
"cmd_leader"                    "333"
"player_level"                  "39"
"player_cur_xp"                 "4999"
"rarity_weights"
{
    "1"     "123"
    "2"     "456"
}
"destroy_used_items"            "1"
"show_csgo_gc_servers_only"     "1"
"prime_status"                  "0"
"item_schema_path"              "custom/items_game.txt"
"overwatch_enabled"             "1"
"allow_unsigned_panorama"       "1"
"mm_probe"                      "1"
"music_kit_stattrak"            "always"
"watch_passthrough"
{
    "enabled"           "1"
    "hello_version"     "12345"
}
"gcmm"
{
    "enabled"           "1"
}
"rcon"
{
    "enabled"           "1"
    "bind_address"      "0.0.0.0"
    "port"              "37016"
    "password"          "hunter2"
}
"log_output"                    "2"
"#;

    fn write_temp(name: &str, content: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(name);
        fs::write(&path, content).expect("write temp config");
        path
    }

    #[test]
    fn unmodelled_keys_survive_a_load_save_cycle() {
        let path = write_temp("csgo_gc_config_roundtrip.txt", FULL_CONFIG);

        let config = ConfigLoader::load(&path).expect("load");
        ConfigLoader::save(&config, &path).expect("save");

        let reloaded = ConfigLoader::load(&path).expect("reload");

        for key in [
            "prime_status",
            "item_schema_path",
            "overwatch_enabled",
            "allow_unsigned_panorama",
            "mm_probe",
            "music_kit_stattrak",
            "watch_passthrough",
            "gcmm",
        ] {
            assert!(
                reloaded.passthrough.contains_key(key),
                "{key} was dropped by a load/save cycle"
            );
        }

        // Values, not just keys.
        assert_eq!(
            reloaded
                .passthrough
                .get("item_schema_path")
                .and_then(|v| v.as_string()),
            Some("custom/items_game.txt")
        );
        assert_eq!(
            reloaded
                .passthrough
                .get("prime_status")
                .and_then(|v| v.as_string()),
            Some("0")
        );
        let watch = reloaded
            .passthrough
            .get("watch_passthrough")
            .and_then(|v| v.as_object())
            .expect("watch_passthrough object");
        assert_eq!(
            watch.get("hello_version").and_then(|v| v.as_string()),
            Some("12345")
        );

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn custom_rarity_weights_are_not_replaced_by_defaults() {
        let path = write_temp("csgo_gc_config_weights.txt", FULL_CONFIG);

        let config = ConfigLoader::load(&path).expect("load");
        assert_eq!(
            config
                .rarity_weights
                .as_ref()
                .and_then(|w| w.get(&1))
                .map(String::as_str),
            Some("123")
        );

        ConfigLoader::save(&config, &path).expect("save");
        let reloaded = ConfigLoader::load(&path).expect("reload");

        let weights = reloaded.rarity_weights.expect("weights preserved");
        assert_eq!(weights.get(&1).map(String::as_str), Some("123"));
        assert_eq!(weights.get(&2).map(String::as_str), Some("456"));
        assert!(
            !weights.contains_key(&99),
            "defaults leaked into a custom table"
        );

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn absent_rarity_weights_are_not_written() {
        let content = r#"
"appid_override" "730"
"#;
        let path = write_temp("csgo_gc_config_no_weights.txt", content);

        let config = ConfigLoader::load(&path).expect("load");
        assert!(config.rarity_weights.is_none());

        ConfigLoader::save(&config, &path).expect("save");
        let written = fs::read_to_string(&path).expect("read back");
        assert!(
            !written.contains("rarity_weights"),
            "csgo_gc's own defaults must stay implicit: {written}"
        );

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn saving_a_config_that_never_loaded_is_refused() {
        let path = std::env::temp_dir().join("csgo_gc_config_never_loaded.txt");
        let error = ConfigLoader::save(&Config::default(), &path).expect_err("must refuse");
        assert!(error.contains("Refusing to write"));
        assert!(!path.exists(), "nothing may be written");
    }

    #[test]
    fn modelled_values_round_trip() {
        let path = write_temp("csgo_gc_config_values.txt", FULL_CONFIG);

        let config = ConfigLoader::load(&path).expect("load");
        assert_eq!(config.appid_override, 730);
        assert_eq!(config.competitive_rank, 18);
        assert_eq!(config.wingman_wins, 77);
        assert_eq!(config.cmd_leader, 333);
        assert_eq!(config.player_cur_xp, 4999);
        assert!(config.destroy_used_items);
        assert!(config.show_csgo_gc_servers_only);
        assert!(config.rcon_enabled);
        assert_eq!(config.rcon_bind_address, "0.0.0.0");
        assert_eq!(config.rcon_password, "hunter2");
        assert_eq!(config.log_output, 2);

        ConfigLoader::save(&config, &path).expect("save");
        let reloaded = ConfigLoader::load(&path).expect("reload");
        assert_eq!(reloaded.appid_override, 730);
        assert_eq!(reloaded.competitive_rank, 18);
        assert_eq!(reloaded.wingman_wins, 77);
        assert_eq!(reloaded.cmd_leader, 333);
        assert_eq!(reloaded.player_cur_xp, 4999);
        assert!(reloaded.rcon_enabled);
        assert_eq!(reloaded.rcon_password, "hunter2");
        assert_eq!(reloaded.log_output, 2);

        let _ = fs::remove_file(&path);
    }
}

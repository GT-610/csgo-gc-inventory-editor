use crate::core::atomic_write::{atomic_write_checked, read_existing};
use crate::inventory::vdf::{VdfParser, VdfValue};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::str::FromStr;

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

const RANK_KEYS: &[&str] = &[
    "competitive_rank",
    "competitive_wins",
    "wingman_rank",
    "wingman_wins",
    "dangerzone_rank",
    "dangerzone_wins",
];
const RCON_KEYS: &[&str] = &["enabled", "bind_address", "port", "password"];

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
    /// Root keys the file actually contained. A modelled key that is absent
    /// takes a placeholder value for the form; writing that placeholder back
    /// would add a key the user never had, and csgo_gc's own default for an
    /// omitted key need not match the placeholder.
    pub present: BTreeSet<String>,
    /// `ranks` subkeys the file contained, for the same reason.
    pub present_ranks: BTreeSet<String>,
    /// `rcon` subkeys the file contained, for the same reason.
    pub present_rcon: BTreeSet<String>,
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
            present: BTreeSet::new(),
            present_ranks: BTreeSet::new(),
            present_rcon: BTreeSet::new(),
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

    /// Records that the user set a root key, so saving writes it even though the
    /// file did not have it. Without this an edit to an omitted key would be
    /// silently dropped, because `save_against` only rewrites present keys.
    pub fn touch(&mut self, key: &str) {
        self.present.insert(key.to_owned());
    }

    /// Same as [`Config::touch`], for a `ranks` subkey.
    pub fn touch_rank(&mut self, key: &str) {
        self.present.insert("ranks".to_owned());
        self.present_ranks.insert(key.to_owned());
    }

    /// Same as [`Config::touch`], for an `rcon` subkey.
    pub fn touch_rcon(&mut self, key: &str) {
        self.present.insert("rcon".to_owned());
        self.present_rcon.insert(key.to_owned());
    }
}

pub struct ConfigLoader;

impl ConfigLoader {
    pub fn load(path: &Path) -> Result<Config, String> {
        let content =
            fs::read_to_string(path).map_err(|e| format!("Failed to read config file: {}", e))?;

        Self::parse(&content).map_err(|e| format!("Failed to parse config file: {e}"))
    }

    pub(crate) fn parse(content: &str) -> Result<Config, String> {
        let (mut vdf, warnings) = VdfParser::parse_gc(content).map_err(|e| e.to_string())?;
        if !warnings.is_empty() {
            return Err(warnings.join("; "));
        }

        let root = ConfigSection {
            values: &vdf,
            prefix: "",
        };
        let mut config = Config::default();
        config.present = vdf.keys().cloned().collect();
        config.appid_override = root.number("appid_override", config.appid_override)?;
        config.vac_banned = root.boolean("vac_banned", config.vac_banned)?;
        config.cmd_friendly = root.number("cmd_friendly", config.cmd_friendly)?;
        config.cmd_teaching = root.number("cmd_teaching", config.cmd_teaching)?;
        config.cmd_leader = root.number("cmd_leader", config.cmd_leader)?;
        config.player_level = root.number("player_level", config.player_level)?;
        config.player_cur_xp = root.number("player_cur_xp", config.player_cur_xp)?;
        config.destroy_used_items =
            root.boolean("destroy_used_items", config.destroy_used_items)?;
        config.show_csgo_gc_servers_only = root.boolean(
            "show_csgo_gc_servers_only",
            config.show_csgo_gc_servers_only,
        )?;
        config.log_output = root.number("log_output", config.log_output)?;

        if let Some(ranks) = root.subsection("ranks")? {
            config.present_ranks = ranks.values.keys().cloned().collect();
            config.competitive_rank = ranks.number("competitive_rank", config.competitive_rank)?;
            config.competitive_wins = ranks.number("competitive_wins", config.competitive_wins)?;
            config.wingman_rank = ranks.number("wingman_rank", config.wingman_rank)?;
            config.wingman_wins = ranks.number("wingman_wins", config.wingman_wins)?;
            config.dangerzone_rank = ranks.number("dangerzone_rank", config.dangerzone_rank)?;
            config.dangerzone_wins = ranks.number("dangerzone_wins", config.dangerzone_wins)?;
        }
        if let Some(rcon) = root.subsection("rcon")? {
            config.present_rcon = rcon.values.keys().cloned().collect();
            config.rcon_enabled = rcon.boolean("enabled", config.rcon_enabled)?;
            config.rcon_bind_address = rcon
                .string("bind_address")?
                .unwrap_or(&config.rcon_bind_address)
                .to_owned();
            config.rcon_port = rcon.number("port", config.rcon_port)?;
            config.rcon_password = rcon
                .string("password")?
                .unwrap_or(&config.rcon_password)
                .to_owned();
        }
        if let Some(weights) = root.subsection("rarity_weights")? {
            let mut parsed = BTreeMap::new();
            for key in weights.values.keys() {
                let rarity = key
                    .parse::<u32>()
                    .map_err(|_| format!("Invalid rarity_weights key '{key}'"))?;
                let weight = weights.string(key)?.expect("key exists");
                if !weight.parse::<f32>().is_ok_and(f32::is_finite) {
                    return Err(format!("Invalid value for 'rarity_weights.{key}'"));
                }
                if parsed.insert(rarity, weight.to_string()).is_some() {
                    return Err(format!("'rarity_weights.{key}' aliases an existing weight"));
                }
            }
            config.rarity_weights = Some(parsed);
        }

        for (section, known) in [("ranks", RANK_KEYS), ("rcon", RCON_KEYS)] {
            if let Some(VdfValue::Object(values)) = vdf.remove(section) {
                let extra: HashMap<_, _> = values
                    .into_iter()
                    .filter(|(key, _)| !known.contains(&key.as_str()))
                    .collect();
                if !extra.is_empty() {
                    config
                        .passthrough
                        .insert(section.to_owned(), VdfValue::Object(extra));
                }
            }
        }
        config.passthrough.extend(
            vdf.into_iter()
                .filter(|(key, _)| !MODELLED_CONFIG_KEYS.contains(&key.as_str())),
        );
        config.loaded_from_file = true;
        Ok(config)
    }

    pub fn save(config: &Config, path: &Path) -> Result<(), String> {
        let existing = read_existing(path)
            .map_err(|error| format!("Failed to read existing config file: {error}"))?;
        if let Some(existing) = existing.as_deref() {
            Self::parse(existing).map_err(|e| format!("Refusing to replace config.txt: {e}"))?;
        }
        Self::save_against(config, path, existing.as_deref()).map(|_| ())
    }

    /// Saves against a snapshot that the caller parsed successfully.
    pub fn save_if_unchanged(
        config: &Config,
        path: &Path,
        expected: &str,
    ) -> Result<String, String> {
        Self::save_against(config, path, Some(expected))
    }

    fn save_against(
        config: &Config,
        path: &Path,
        expected: Option<&str>,
    ) -> Result<String, String> {
        if !config.loaded_from_file {
            return Err(
                "Refusing to write config.txt: no configuration was read from disk, so saving \
                 would replace the existing file with placeholder values"
                    .to_string(),
            );
        }

        let mut ranks = preserved_section(config, "ranks");
        // Only rewrite keys the file already had. `Config::default()` fills the
        // form for display; writing those placeholders back would add keys the
        // user never set, and csgo_gc's default for an omitted key need not
        // equal the placeholder.
        let write = |section: &mut BTreeMap<String, VdfValue>,
                     present: &BTreeSet<String>,
                     key: &str,
                     value: String| {
            if present.contains(key) {
                section.insert(key.to_string(), VdfValue::String(value));
            }
        };
        write(
            &mut ranks,
            &config.present_ranks,
            "competitive_rank",
            config.competitive_rank.to_string(),
        );
        write(
            &mut ranks,
            &config.present_ranks,
            "competitive_wins",
            config.competitive_wins.to_string(),
        );
        write(
            &mut ranks,
            &config.present_ranks,
            "wingman_rank",
            config.wingman_rank.to_string(),
        );
        write(
            &mut ranks,
            &config.present_ranks,
            "wingman_wins",
            config.wingman_wins.to_string(),
        );
        write(
            &mut ranks,
            &config.present_ranks,
            "dangerzone_rank",
            config.dangerzone_rank.to_string(),
        );
        write(
            &mut ranks,
            &config.present_ranks,
            "dangerzone_wins",
            config.dangerzone_wins.to_string(),
        );

        // Preserved keys first; the modelled keys below overwrite on collision.
        let mut root: BTreeMap<String, VdfValue> = config.passthrough.clone();
        let present = &config.present;

        write(
            &mut root,
            present,
            "appid_override",
            config.appid_override.to_string(),
        );
        if present.contains("ranks") {
            root.insert(
                "ranks".to_string(),
                VdfValue::Object(ranks.into_iter().collect()),
            );
        }
        write(
            &mut root,
            present,
            "vac_banned",
            bool_str(config.vac_banned).to_string(),
        );
        write(
            &mut root,
            present,
            "cmd_friendly",
            config.cmd_friendly.to_string(),
        );
        write(
            &mut root,
            present,
            "cmd_teaching",
            config.cmd_teaching.to_string(),
        );
        write(
            &mut root,
            present,
            "cmd_leader",
            config.cmd_leader.to_string(),
        );
        write(
            &mut root,
            present,
            "player_level",
            config.player_level.to_string(),
        );
        write(
            &mut root,
            present,
            "player_cur_xp",
            config.player_cur_xp.to_string(),
        );
        write(
            &mut root,
            present,
            "destroy_used_items",
            bool_str(config.destroy_used_items).to_string(),
        );
        write(
            &mut root,
            present,
            "show_csgo_gc_servers_only",
            bool_str(config.show_csgo_gc_servers_only).to_string(),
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

        if present.contains("rcon") {
            let mut rcon = preserved_section(config, "rcon");
            write(
                &mut rcon,
                &config.present_rcon,
                "enabled",
                bool_str(config.rcon_enabled).to_string(),
            );
            write(
                &mut rcon,
                &config.present_rcon,
                "bind_address",
                config.rcon_bind_address.clone(),
            );
            write(
                &mut rcon,
                &config.present_rcon,
                "port",
                config.rcon_port.to_string(),
            );
            write(
                &mut rcon,
                &config.present_rcon,
                "password",
                config.rcon_password.clone(),
            );
            root.insert(
                "rcon".to_string(),
                VdfValue::Object(rcon.into_iter().collect()),
            );
        }
        write(
            &mut root,
            present,
            "log_output",
            config.log_output.to_string(),
        );

        let content = VdfParser::to_gc_string(&VdfValue::Object(root.into_iter().collect()))
            .map_err(|e| format!("Failed to serialize config file: {e}"))?;
        Self::parse(&content).map_err(|e| format!("Failed to serialize config file: {e}"))?;
        atomic_write_checked(path, content.as_bytes(), expected)
            .map_err(|e| format!("Failed to write config file: {e}"))?;
        Ok(content)
    }
}

struct ConfigSection<'a> {
    values: &'a HashMap<String, VdfValue>,
    prefix: &'static str,
}

impl<'a> ConfigSection<'a> {
    fn subsection(&self, key: &'static str) -> Result<Option<Self>, String> {
        self.values
            .get(key)
            .map(|value| {
                let values = value
                    .as_object()
                    .ok_or_else(|| format!("'{key}' must be an object"))?;
                Ok(Self {
                    values,
                    prefix: key,
                })
            })
            .transpose()
    }

    fn key_path(&self, key: &str) -> String {
        if self.prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{}.{key}", self.prefix)
        }
    }

    fn string(&self, key: &str) -> Result<Option<&'a str>, String> {
        self.values
            .get(key)
            .map(|value| {
                value
                    .as_string()
                    .ok_or_else(|| format!("'{}' must be a string", self.key_path(key)))
            })
            .transpose()
    }

    fn number<T: FromStr>(&self, key: &str, fallback: T) -> Result<T, String> {
        match self.string(key)? {
            Some(value) => value
                .parse()
                .map_err(|_| format!("Invalid number for '{}'", self.key_path(key))),
            None => Ok(fallback),
        }
    }

    fn boolean(&self, key: &str, fallback: bool) -> Result<bool, String> {
        // GC uses FromString<int> and treats all nonzero integers as true.
        Ok(self.number::<i32>(key, i32::from(fallback))? != 0)
    }
}

fn preserved_section(config: &Config, key: &str) -> BTreeMap<String, VdfValue> {
    config
        .passthrough
        .get(key)
        .and_then(VdfValue::as_object)
        .map(|entries| {
            entries
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default()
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
    fn omitted_keys_stay_absent_after_a_save() {
        // The form shows `Config::default()` values for these, but the file
        // never had them. Writing the placeholders back would invent keys, and
        // csgo_gc's default for an omitted key need not equal the placeholder.
        let content = r#"
"appid_override" "730"
"rcon"
{
	"enabled" "1"
}
"#;
        let path = write_temp("csgo_gc_config_omitted_keys.txt", content);

        let config = ConfigLoader::load(&path).expect("load");
        ConfigLoader::save(&config, &path).expect("save");
        let written = fs::read_to_string(&path).expect("read back");

        for key in [
            "player_level",
            "player_cur_xp",
            "cmd_friendly",
            "cmd_teaching",
            "cmd_leader",
            "vac_banned",
            "destroy_used_items",
            "show_csgo_gc_servers_only",
            "log_output",
        ] {
            assert!(
                !written.contains(key),
                "omitted key '{key}' must stay absent: {written}"
            );
        }
        // Keys the file did have are still written, including inside `rcon`.
        assert!(written.contains("appid_override"), "{written}");
        assert!(written.contains("\"enabled\""), "{written}");
        assert!(!written.contains("\"port\""), "{written}");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn editing_an_omitted_key_makes_it_save() {
        // The file has no `player_level`. Editing it must add the key rather
        // than silently dropping the user's change.
        let content = r#"
"appid_override" "730"
"#;
        let path = write_temp("csgo_gc_config_edited_omitted.txt", content);

        let mut config = ConfigLoader::load(&path).expect("load");
        assert!(!config.present.contains("player_level"));
        config.player_level = 25;
        config.touch("player_level");

        ConfigLoader::save(&config, &path).expect("save");
        let written = fs::read_to_string(&path).expect("read back");
        assert!(written.contains("player_level"), "{written}");
        assert!(written.contains("25"), "{written}");
        // Untouched omitted keys are still absent.
        assert!(!written.contains("player_cur_xp"), "{written}");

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
    fn malformed_modeled_values_are_not_replaced_by_defaults() {
        use crate::core::atomic_write::test_support::TestDir;
        let dir = TestDir::new();
        let path = dir.path().join("config.txt");
        let loaded = ConfigLoader::parse(FULL_CONFIG).unwrap();

        for (original, key) in [
            (r#""appid_override" "invalid""#, "appid_override"),
            (
                r#""ranks" { "competitive_rank" {} }"#,
                "ranks.competitive_rank",
            ),
            (r#""rcon" { "port" "65536" }"#, "rcon.port"),
            (r#""rarity_weights" { "2" "NaN" }"#, "rarity_weights.2"),
            (r#""rarity_weights" { "1" "4" "01" "3" }"#, "aliases"),
            (r#""vac_banned" "true""#, "vac_banned"),
            (r#""log_output" "1" "log_output" "2""#, "Duplicate VDF key"),
        ] {
            fs::write(&path, original).unwrap();
            assert!(ConfigLoader::load(&path).unwrap_err().contains(key));
            let error = ConfigLoader::save(&loaded, &path).unwrap_err();
            assert!(error.contains(key), "unexpected error: {error}");
            assert_eq!(fs::read(&path).unwrap(), original.as_bytes());
        }
    }

    #[test]
    fn config_preserves_empty_rarity_weights_literal_backslashes_and_nested_extras() {
        use crate::core::atomic_write::test_support::TestDir;
        let dir = TestDir::new();
        let path = dir.path().join("config.txt");
        let original = r#"
// Documented example configs use comments.
"item_schema_path" "C:\new\csgo\items_game.txt" // Test inline comment too.
"ranks" { "competitive_rank" "5" "future_rank" "11" }
"rcon" { "password" "local\steam" "future_flag" { "enabled" "1" } }
"rarity_weights" {}
"#;
        fs::write(&path, original).unwrap();
        let mut config = ConfigLoader::load(&path).unwrap();
        assert_eq!(config.rcon_password, r"local\steam");
        assert_eq!(config.rarity_weights, Some(BTreeMap::new()));
        assert_eq!(
            config.passthrough["item_schema_path"].as_string(),
            Some(r"C:\new\csgo\items_game.txt")
        );
        config.competitive_rank = 6;
        ConfigLoader::save(&config, &path).unwrap();
        let loaded = ConfigLoader::load(&path).unwrap();
        assert_eq!(loaded.passthrough, config.passthrough);
        assert_eq!(loaded.rcon_password, config.rcon_password);
        assert_eq!(loaded.rarity_weights, config.rarity_weights);
        assert_eq!(loaded.competitive_rank, 6);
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

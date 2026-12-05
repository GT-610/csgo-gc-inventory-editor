use crate::inventory::models::{DefaultEquip, Inventory, Item, MAX_OFFLINE_ITEM_ID};
use crate::inventory::vdf::{VdfParser, VdfValue};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Error, ErrorKind};

pub trait InventoryParser: Send + Sync {
    fn parse(&self, content: &str) -> Result<Inventory, Box<dyn std::error::Error + Send + Sync>>;
    fn serialize(
        &self,
        inventory: &Inventory,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>>;
}

/// Top-level keys the editor models itself. Everything else is preserved
/// verbatim in `Inventory::passthrough`.
const MODELLED_ROOT_KEYS: &[&str] = &["items", "default_equips"];

/// Item keys the editor models itself. Everything else goes to `Item::passthrough`.
const MODELLED_ITEM_KEYS: &[&str] = &[
    "inventory",
    "def_index",
    "level",
    "quality",
    "flags",
    "origin",
    "in_use",
    "rarity",
    "custom_name",
    "attributes",
    "equipped_state",
];

/// An inventory that parsed with recoverable problems. The inventory is usable;
/// `warnings` describes what was skipped.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ParseWarnings {
    pub messages: Vec<String>,
}

impl ParseWarnings {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }
}

pub struct VdfInventoryParser;

impl VdfInventoryParser {
    /// Parses `content`, collecting per-item problems as warnings instead of
    /// failing the whole file. A single malformed item previously aborted the
    /// entire inventory load.
    pub fn parse_with_warnings(
        &self,
        content: &str,
    ) -> Result<(Inventory, ParseWarnings), Box<dyn std::error::Error + Send + Sync>> {
        let (vdf, messages) = VdfParser::parse_gc(content)?;
        let mut warnings = ParseWarnings { messages };

        let items_obj = match vdf.get("items") {
            Some(VdfValue::Object(items)) => Some(items),
            Some(_) => {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "'items' section must be an object",
                )));
            }
            None => None,
        };

        let default_equips_obj = match vdf.get("default_equips") {
            Some(VdfValue::Object(equips)) => Some(equips),
            Some(_) => {
                warnings
                    .messages
                    .push("'default_equips' section must be an object".into());
                None
            }
            None => None,
        };

        let mut items = Vec::new();
        let mut item_ids = HashSet::new();

        if let Some(items_obj) = items_obj {
            // Sorted so that duplicate-id warnings and item order do not depend
            // on HashMap iteration order.
            let mut entries: Vec<(&String, &VdfValue)> = items_obj.iter().collect();
            entries.sort_by(|a, b| {
                let a_num = a.0.parse::<u64>();
                let b_num = b.0.parse::<u64>();
                match (a_num, b_num) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    (Err(_), Err(_)) => a.0.cmp(b.0),
                }
            });

            for (key, item_value) in entries {
                let Some(item_obj) = item_value.as_object() else {
                    warnings
                        .messages
                        .push(format!("Item '{key}' is not an object; skipped"));
                    continue;
                };
                let Ok(id) = key.parse::<u64>() else {
                    warnings
                        .messages
                        .push(format!("Item key '{key}' is not a number; skipped"));
                    continue;
                };
                if !(1..=MAX_OFFLINE_ITEM_ID).contains(&id) {
                    warnings.messages.push(format!(
                        "Item key '{key}' is outside the GC's valid range; skipped"
                    ));
                    continue;
                }
                if !item_ids.insert(id) {
                    warnings
                        .messages
                        .push(format!("Item key '{key}' aliases ID {id}; skipped"));
                    continue;
                }
                match parse_item(id, item_obj) {
                    Ok(item) => items.push(item),
                    Err(e) => warnings
                        .messages
                        .push(format!("Item {id} could not be read ({e}); skipped")),
                }
            }
        }

        let mut default_equips = HashMap::new();

        if let Some(equips_obj) = default_equips_obj {
            for (key, equip_value) in equips_obj {
                let Some(equip_obj) = equip_value.as_object() else {
                    warnings.messages.push(format!(
                        "default_equips entry '{key}' is not an object; skipped"
                    ));
                    continue;
                };
                let Ok(class_id) = key.parse::<u32>() else {
                    warnings.messages.push(format!(
                        "default_equips key '{key}' is not a number; skipped"
                    ));
                    continue;
                };
                if default_equips.contains_key(&class_id) {
                    warnings.messages.push(format!(
                        "default_equips key '{key}' aliases an existing definition; skipped"
                    ));
                    continue;
                }
                if equip_obj
                    .keys()
                    .any(|key| key != "class_id" && key != "slot_id")
                {
                    warnings.messages.push(format!(
                        "default_equips entry '{key}' has fields the editor cannot save safely"
                    ));
                }
                match (
                    get_number(equip_obj, "class_id"),
                    get_number(equip_obj, "slot_id"),
                ) {
                    (Ok(class_id_value), Ok(slot_id)) => {
                        default_equips.insert(
                            class_id,
                            DefaultEquip {
                                class_id: class_id_value,
                                slot_id,
                            },
                        );
                    }
                    (Err(e), _) | (_, Err(e)) => warnings.messages.push(format!(
                        "default_equips entry '{key}' could not be read ({e}); skipped"
                    )),
                }
            }
        }

        let passthrough = collect_passthrough(&vdf, MODELLED_ROOT_KEYS);

        Ok((
            Inventory {
                items,
                default_equips,
                passthrough,
            },
            warnings,
        ))
    }
}

impl InventoryParser for VdfInventoryParser {
    fn parse(&self, content: &str) -> Result<Inventory, Box<dyn std::error::Error + Send + Sync>> {
        let (inventory, warnings) = self.parse_with_warnings(content)?;
        if !warnings.is_empty() {
            return Err(Box::new(Error::new(
                ErrorKind::InvalidData,
                warnings.messages.join("; "),
            )));
        }
        Ok(inventory)
    }

    fn serialize(
        &self,
        inventory: &Inventory,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let mut items_obj = BTreeMap::new();

        for item in &inventory.items {
            if !(1..=MAX_OFFLINE_ITEM_ID).contains(&item.id) {
                return Err(invalid_data(format!(
                    "Item ID {} is outside the GC's valid range",
                    item.id
                ))
                .into());
            }
            if u32::try_from(item.inventory).is_err() {
                return Err(invalid_data(format!(
                    "Item {} has an out-of-range inventory position",
                    item.id
                ))
                .into());
            }
            let key = item.id.to_string();
            if items_obj
                .insert(key, VdfValue::Object(serialize_item(item)))
                .is_some()
            {
                return Err(invalid_data(format!("Duplicate item ID {}", item.id)).into());
            }
        }

        let mut default_equips_obj = BTreeMap::new();

        for (class_id, equip) in &inventory.default_equips {
            let mut equip_obj = BTreeMap::new();
            equip_obj.insert(
                "class_id".to_string(),
                VdfValue::String(equip.class_id.to_string()),
            );
            equip_obj.insert(
                "slot_id".to_string(),
                VdfValue::String(equip.slot_id.to_string()),
            );
            default_equips_obj.insert(
                class_id.to_string(),
                VdfValue::Object(equip_obj.into_iter().collect()),
            );
        }

        let mut vdf: BTreeMap<String, VdfValue> = BTreeMap::new();
        // Preserved blocks first; `items` and `default_equips` below overwrite
        // any same-named entry, so a stale passthrough copy cannot shadow the
        // modelled data.
        for (key, value) in &inventory.passthrough {
            vdf.insert(key.clone(), value.clone());
        }
        vdf.insert(
            "items".to_string(),
            VdfValue::Object(items_obj.into_iter().collect()),
        );
        if !inventory.default_equips.is_empty() {
            vdf.insert(
                "default_equips".to_string(),
                VdfValue::Object(default_equips_obj.into_iter().collect()),
            );
        } else {
            vdf.remove("default_equips");
        }

        Ok(VdfParser::to_gc_string(&VdfValue::Object(
            vdf.into_iter().collect(),
        ))?)
    }
}

/// Copies every key not in `modelled` into a sorted map so unknown blocks
/// survive a load/save cycle byte-for-byte in content.
fn collect_passthrough(
    obj: &HashMap<String, VdfValue>,
    modelled: &[&str],
) -> BTreeMap<String, VdfValue> {
    obj.iter()
        .filter(|(key, _)| !modelled.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn parse_item(
    id: u64,
    obj: &HashMap<String, VdfValue>,
) -> Result<Item, Box<dyn std::error::Error + Send + Sync>> {
    Ok(Item {
        id,
        inventory: u64::from(get_number::<u32>(obj, "inventory")?),
        def_index: get_number(obj, "def_index")?,
        level: get_number(obj, "level")?,
        quality: get_number(obj, "quality")?,
        flags: get_number(obj, "flags")?,
        origin: get_number(obj, "origin")?,
        in_use: get_number(obj, "in_use")?,
        rarity: get_number(obj, "rarity")?,
        custom_name: obj
            .get("custom_name")
            .map(|value| {
                value
                    .as_string()
                    .map(str::to_owned)
                    .ok_or_else(|| invalid_data("'custom_name' must be a string"))
            })
            .transpose()?,
        attributes: parse_indexed_strings(obj, "attributes")?,
        equipped_state: parse_indexed_strings(obj, "equipped_state")?,
        passthrough: collect_passthrough(obj, MODELLED_ITEM_KEYS),
    })
}

fn parse_indexed_strings(
    obj: &HashMap<String, VdfValue>,
    section: &str,
) -> Result<HashMap<u32, String>, Error> {
    let mut parsed = HashMap::new();
    let Some(value) = obj.get(section) else {
        return Ok(parsed);
    };
    let entries = value
        .as_object()
        .ok_or_else(|| invalid_data(format!("'{section}' must be an object")))?;
    for (key, value) in entries {
        let id = key
            .parse()
            .map_err(|_| invalid_data(format!("Invalid key '{key}' in '{section}'")))?;
        let text = value
            .as_string()
            .ok_or_else(|| invalid_data(format!("'{section}.{key}' must be a string")))?;
        if section == "equipped_state" && text.parse::<u32>().is_err() {
            return Err(invalid_data(format!(
                "'{section}.{key}' must be an unsigned integer"
            )));
        }
        if parsed.insert(id, text.to_owned()).is_some() {
            return Err(invalid_data(format!(
                "'{section}.{key}' aliases an existing entry"
            )));
        }
    }
    Ok(parsed)
}

fn serialize_item(item: &Item) -> HashMap<String, VdfValue> {
    let mut obj = BTreeMap::new();

    // Preserved keys first so the modelled fields below win on collision.
    for (key, value) in &item.passthrough {
        obj.insert(key.clone(), value.clone());
    }

    obj.insert(
        "inventory".to_string(),
        VdfValue::String(item.inventory.to_string()),
    );
    obj.insert(
        "def_index".to_string(),
        VdfValue::String(item.def_index.to_string()),
    );
    obj.insert(
        "level".to_string(),
        VdfValue::String(item.level.to_string()),
    );
    obj.insert(
        "quality".to_string(),
        VdfValue::String(item.quality.to_string()),
    );
    obj.insert(
        "flags".to_string(),
        VdfValue::String(item.flags.to_string()),
    );
    obj.insert(
        "origin".to_string(),
        VdfValue::String(item.origin.to_string()),
    );

    if let Some(name) = &item.custom_name {
        obj.insert("custom_name".to_string(), VdfValue::String(name.clone()));
    }

    obj.insert(
        "in_use".to_string(),
        VdfValue::String(item.in_use.to_string()),
    );
    obj.insert(
        "rarity".to_string(),
        VdfValue::String(item.rarity.to_string()),
    );

    if !item.attributes.is_empty() {
        let mut attrs = BTreeMap::new();
        for (key, value) in &item.attributes {
            attrs.insert(key.to_string(), VdfValue::String(value.clone()));
        }
        obj.insert(
            "attributes".to_string(),
            VdfValue::Object(attrs.into_iter().collect()),
        );
    }

    if !item.equipped_state.is_empty() {
        let mut equips = BTreeMap::new();
        for (key, value) in &item.equipped_state {
            equips.insert(key.to_string(), VdfValue::String(value.clone()));
        }
        obj.insert(
            "equipped_state".to_string(),
            VdfValue::Object(equips.into_iter().collect()),
        );
    }

    obj.into_iter().collect()
}

fn invalid_data(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidData, message.into())
}

fn get_number<T: std::str::FromStr>(
    obj: &HashMap<String, VdfValue>,
    key: &str,
) -> Result<T, Error> {
    obj.get(key)
        .ok_or_else(|| invalid_data(format!("Missing '{key}'")))?
        .as_string()
        .ok_or_else(|| invalid_data(format!("'{key}' must be a string")))?
        .parse()
        .map_err(|_| invalid_data(format!("Invalid value for '{key}'")))
}

#[cfg(test)]
mod tests {
    use super::{InventoryParser, VdfInventoryParser};

    #[test]
    fn parses_empty_file_as_empty_inventory() {
        let inventory = VdfInventoryParser.parse("").unwrap();

        assert!(inventory.items.is_empty());
        assert!(inventory.default_equips.is_empty());
    }

    #[test]
    fn parses_default_equips_without_items_section() {
        let content = r#"
            "default_equips"
            {
                "61"
                {
                    "class_id" "3"
                    "slot_id" "2"
                }
            }
        "#;

        let inventory = VdfInventoryParser.parse(content).unwrap();

        assert!(inventory.items.is_empty());
        assert_eq!(inventory.default_equips.len(), 1);
        let equip = inventory.default_equips.get(&61).unwrap();
        assert_eq!(equip.class_id, 3);
        assert_eq!(equip.slot_id, 2);
    }

    #[test]
    fn parses_inventory_with_utf8_bom() {
        let content = "\u{feff}\"items\"\n{\n}\n";

        let inventory = VdfInventoryParser.parse(content).unwrap();

        assert!(inventory.items.is_empty());
        assert!(inventory.default_equips.is_empty());
    }

    #[test]
    fn parses_existing_items_section() {
        let content = r#"
            "items"
            {
                "42"
                {
                    "inventory" "7"
                    "def_index" "507"
                    "level" "1"
                    "quality" "3"
                    "flags" "0"
                    "origin" "24"
                    "in_use" "0"
                    "rarity" "6"
                }
            }
        "#;

        let inventory = VdfInventoryParser.parse(content).unwrap();

        assert_eq!(inventory.items.len(), 1);
        assert_eq!(inventory.items[0].id, 42);
        assert_eq!(inventory.items[0].inventory, 7);
    }

    #[test]
    fn rejects_non_object_items_section() {
        let error = VdfInventoryParser
            .parse(r#""items" "invalid""#)
            .unwrap_err();

        assert_eq!(error.to_string(), "'items' section must be an object");
    }

    #[test]
    fn parses_non_ascii_custom_name() {
        // 回归 #21：非 ASCII 命名不能被拆成 Latin-1 字符
        let content = r#"
            "items"
            {
                "42"
                {
                    "inventory" "7"
                    "def_index" "507"
                    "level" "1"
                    "quality" "3"
                    "flags" "0"
                    "origin" "24"
                    "custom_name" "一枝红杏出墙来"
                    "in_use" "0"
                    "rarity" "6"
                }
            }
        "#;

        let inventory = VdfInventoryParser.parse(content).unwrap();

        assert_eq!(
            inventory.items[0].custom_name.as_deref(),
            Some("一枝红杏出墙来")
        );
    }

    #[test]
    fn roundtrip_keeps_non_ascii_names_unchanged() {
        // 回归 #21：修复前每次读→写都会让字符串变长，第二次序列化必然与第一次不同
        let content = r#"
            "items"
            {
                "42"
                {
                    "inventory" "7"
                    "def_index" "507"
                    "level" "1"
                    "quality" "3"
                    "flags" "0"
                    "origin" "24"
                    "custom_name" "一枝红杏出墙来"
                    "in_use" "0"
                    "rarity" "6"
                }
            }
        "#;

        let first = VdfInventoryParser
            .serialize(&VdfInventoryParser.parse(content).unwrap())
            .unwrap();
        let second = VdfInventoryParser
            .serialize(&VdfInventoryParser.parse(&first).unwrap())
            .unwrap();

        assert!(first.contains("一枝红杏出墙来"));
        assert_eq!(first, second);
    }

    /// A file shaped like what csgo_gc's `Inventory::WriteToFile()` emits.
    ///
    /// `KeyValue::WriteToFile(f, 0)` does not emit the root key's own name, so
    /// the top-level blocks sit at the file root without an `"inventory"`
    /// wrapper.
    const FULL_INVENTORY: &str = r#"
"format_version"        "1"
"player_state"
{
    "configured_level"  "39"
    "configured_xp"     "4999"
    "level"             "40"
    "xp"                "1234"
}
"items"
{
    "42"
    {
        "inventory"     "7"
        "def_index"     "507"
        "level"         "1"
        "quality"       "3"
        "flags"         "0"
        "origin"        "24"
        "in_use"        "0"
        "rarity"        "6"
        "attributes"
        {
            "6"         "38"
            "8"         "0.123456789"
        }
        "equipped_state"
        {
            "2"         "3"
        }
    }
}
"stats_subscription"
{
    "time_initiated"    "1700000000"
}
"seasonal_operations"
{
    "12"
    {
        "tier_unlocked"      "5"
        "premium_tiers"      "2"
        "mission_id"         "345"
        "missions_completed" "7"
        "redeemable_balance" "99"
        "season_pass_time"   "1700000001"
    }
}
"default_equips"
{
    "61"
    {
        "class_id"   "3"
        "slot_id"    "2"
    }
}
"event_favorites"
{
    "1152931504606846976"    "1"
}
"#;

    #[test]
    fn unmodelled_top_level_blocks_survive_a_load_save_cycle() {
        let written = VdfInventoryParser
            .serialize(&VdfInventoryParser.parse(FULL_INVENTORY).unwrap())
            .unwrap();
        let reloaded = VdfInventoryParser.parse(&written).unwrap();

        for key in [
            "format_version",
            "player_state",
            "stats_subscription",
            "seasonal_operations",
            "event_favorites",
        ] {
            assert!(
                reloaded.passthrough.contains_key(key),
                "{key} was dropped by a load/save cycle"
            );
        }

        // Values, not just keys: dropping player_state resets level and XP.
        let player_state = reloaded
            .passthrough
            .get("player_state")
            .and_then(|v| v.as_object())
            .expect("player_state object");
        assert_eq!(
            player_state.get("level").and_then(|v| v.as_string()),
            Some("40")
        );
        assert_eq!(
            player_state.get("xp").and_then(|v| v.as_string()),
            Some("1234")
        );

        let subscription = reloaded
            .passthrough
            .get("stats_subscription")
            .and_then(|v| v.as_object())
            .expect("stats_subscription object");
        assert_eq!(
            subscription
                .get("time_initiated")
                .and_then(|v| v.as_string()),
            Some("1700000000")
        );

        let season = reloaded
            .passthrough
            .get("seasonal_operations")
            .and_then(|v| v.as_object())
            .and_then(|o| o.get("12"))
            .and_then(|v| v.as_object())
            .expect("seasonal_operations[12] object");
        assert_eq!(
            season.get("tier_unlocked").and_then(|v| v.as_string()),
            Some("5")
        );
        assert_eq!(
            season.get("redeemable_balance").and_then(|v| v.as_string()),
            Some("99")
        );

        let favorites = reloaded
            .passthrough
            .get("event_favorites")
            .and_then(|v| v.as_object())
            .expect("event_favorites object");
        assert_eq!(
            favorites
                .get("1152931504606846976")
                .and_then(|v| v.as_string()),
            Some("1")
        );
    }

    #[test]
    fn serializing_twice_is_stable() {
        let first = VdfInventoryParser
            .serialize(&VdfInventoryParser.parse(FULL_INVENTORY).unwrap())
            .unwrap();
        let second = VdfInventoryParser
            .serialize(&VdfInventoryParser.parse(&first).unwrap())
            .unwrap();

        assert_eq!(first, second, "a load/save cycle must be idempotent");
    }

    #[test]
    fn modelled_item_fields_survive_a_load_save_cycle() {
        let reloaded = VdfInventoryParser
            .parse(
                &VdfInventoryParser
                    .serialize(&VdfInventoryParser.parse(FULL_INVENTORY).unwrap())
                    .unwrap(),
            )
            .unwrap();

        assert_eq!(reloaded.items.len(), 1);
        let item = &reloaded.items[0];
        assert_eq!(item.id, 42);
        assert_eq!(item.inventory, 7);
        assert_eq!(item.def_index, 507);
        assert_eq!(item.quality, 3);
        assert_eq!(item.origin, 24);
        assert_eq!(item.rarity, 6);
        assert_eq!(item.attributes.get(&6).map(String::as_str), Some("38"));
        assert_eq!(
            item.attributes.get(&8).map(String::as_str),
            Some("0.123456789")
        );
        assert_eq!(item.equipped_state.get(&2).map(String::as_str), Some("3"));

        assert_eq!(reloaded.default_equips.len(), 1);
        let equip = reloaded.default_equips.get(&61).unwrap();
        assert_eq!(equip.class_id, 3);
        assert_eq!(equip.slot_id, 2);
    }

    #[test]
    fn unknown_item_keys_are_preserved() {
        let content = r#"
"items"
{
    "7"
    {
        "inventory" "1"
        "def_index" "507"
        "level" "1"
        "quality" "4"
        "flags" "0"
        "origin" "0"
        "in_use" "0"
        "rarity" "0"
        "future_item_key" "keep-me"
    }
}
"#;

        let written = VdfInventoryParser
            .serialize(&VdfInventoryParser.parse(content).unwrap())
            .unwrap();
        let reloaded = VdfInventoryParser.parse(&written).unwrap();

        assert_eq!(
            reloaded.items[0]
                .passthrough
                .get("future_item_key")
                .and_then(|v| v.as_string()),
            Some("keep-me")
        );
    }

    #[test]
    fn one_malformed_item_does_not_abort_the_whole_inventory() {
        let content = r#"
"items"
{
    "1"
    {
        "inventory" "1"
        "def_index" "507"
        "level" "1"
        "quality" "4"
        "flags" "0"
        "origin" "0"
        "in_use" "0"
        "rarity" "0"
    }
    "2"
    {
        "inventory" "2"
        "def_index" "not-a-number"
    }
    "3"
    {
        "inventory" "3"
        "def_index" "508"
        "level" "1"
        "quality" "4"
        "flags" "0"
        "origin" "0"
        "in_use" "0"
        "rarity" "0"
    }
}
"#;

        let (inventory, warnings) = VdfInventoryParser.parse_with_warnings(content).unwrap();

        let ids: Vec<u64> = inventory.items.iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![1, 3], "the two valid items must still load");
        assert_eq!(warnings.messages.len(), 1);
        assert!(
            warnings.messages[0].contains("Item 2"),
            "the skipped item must be reported: {:?}",
            warnings.messages
        );
    }

    #[test]
    fn a_non_numeric_item_key_is_reported_not_fatal() {
        let content = r#"
"items"
{
    "1"
    {
        "inventory" "1"
        "def_index" "507"
        "level" "1"
        "quality" "4"
        "flags" "0"
        "origin" "0"
        "in_use" "0"
        "rarity" "0"
    }
    "default"
    {
        "inventory" "2"
        "def_index" "508"
        "level" "1"
        "quality" "4"
        "flags" "0"
        "origin" "0"
        "in_use" "0"
        "rarity" "0"
    }
}
"#;

        let (inventory, warnings) = VdfInventoryParser.parse_with_warnings(content).unwrap();

        assert_eq!(inventory.items.len(), 1);
        assert_eq!(inventory.items[0].id, 1);
        assert_eq!(warnings.messages.len(), 1);
        assert!(warnings.messages[0].contains("default"));
    }

    #[test]
    fn malformed_nested_item_fields_are_reported() {
        for (old, replacement, expected) in [
            (
                "\"attributes\"",
                "\"attributes\" \"wrong\" \"ignored\"",
                "attributes",
            ),
            ("\"6\"         \"38\"", "\"6\" {}", "attributes.6"),
            (
                "\"6\"         \"38\"",
                "\"6\" \"38\" \"06\" \"39\"",
                "aliases",
            ),
            (
                "\"2\"         \"3\"",
                "\"2\" \"bad slot\"",
                "equipped_state.2",
            ),
        ] {
            let content = FULL_INVENTORY.replacen(old, replacement, 1);
            assert_ne!(content, FULL_INVENTORY);
            let (inventory, warnings) = VdfInventoryParser.parse_with_warnings(&content).unwrap();
            assert!(inventory.items.is_empty());
            assert!(
                warnings.messages.iter().any(|msg| msg.contains(expected)),
                "{warnings:?}"
            );
            assert!(VdfInventoryParser.parse(&content).is_err());
        }
    }

    #[test]
    fn duplicate_and_out_of_range_item_ids_are_rejected_on_save() {
        let mut inventory = VdfInventoryParser.parse(FULL_INVENTORY).unwrap();
        inventory.items.push(inventory.items[0].clone());
        assert!(
            VdfInventoryParser
                .serialize(&inventory)
                .unwrap_err()
                .to_string()
                .contains("Duplicate item ID")
        );
        inventory.items[1].id = super::MAX_OFFLINE_ITEM_ID + 1;
        assert!(
            VdfInventoryParser
                .serialize(&inventory)
                .unwrap_err()
                .to_string()
                .contains("valid range")
        );
    }

    #[test]
    fn unacknowledged_inventory_values_round_trip() {
        let content = r#"
"items"
{
    "1"
    {
        "inventory" "1073741824"
        "def_index" "507"
        "level" "1"
        "quality" "4"
        "flags" "0"
        "origin" "0"
        "in_use" "0"
        "rarity" "0"
    }
}
"#;

        let inventory = VdfInventoryParser.parse(content).unwrap();
        assert!(inventory.items[0].is_unacknowledged());
        assert_eq!(inventory.items[0].inventory, 1 << 30);

        let reloaded = VdfInventoryParser
            .parse(&VdfInventoryParser.serialize(&inventory).unwrap())
            .unwrap();
        assert!(reloaded.items[0].is_unacknowledged());
    }
}

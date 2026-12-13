use crate::inventory::item_attribute::ItemAttribute;
use crate::inventory::{GameTranslation, Item, ItemsGame};
use crate::online_data::models::{InventorySkinItem, OnlineGameData};
use std::sync::Arc;

pub enum DataProvider {
    Local {
        items_game: Arc<ItemsGame>,
        translations: Arc<GameTranslation>,
    },
    Online {
        data: Arc<OnlineGameData>,
        items_game: Arc<ItemsGame>,
        translations: Arc<GameTranslation>,
    },
}

impl DataProvider {
    pub fn get_item_display_name(&self, def_index: u32) -> String {
        let (items_game, translations) = match self {
            DataProvider::Local {
                items_game,
                translations,
            }
            | DataProvider::Online {
                items_game,
                translations,
                ..
            } => (items_game, translations),
        };
        items_game.get_item_display_name(def_index, translations)
    }

    // Get skin display name from online inventory data (requires weapon_id and paint_index)
    pub fn get_skin_display_name(&self, weapon_id: u32, paint_index: u32) -> Option<String> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            } => items_game.get_paint_kit_display_name(paint_index, translations),
            DataProvider::Online {
                data,
                items_game,
                translations,
            } => {
                // Try online inventory data first
                if let Some(skin) = data.get_inventory_skin(weapon_id, paint_index) {
                    return Some(skin.name.clone());
                }
                // Fallback to local data
                items_game.get_paint_kit_display_name(paint_index, translations)
            }
        }
    }

    pub fn get_sticker_kit_display_name(&self, sticker_index: u32) -> Option<String> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            } => items_game.get_sticker_kit_display_name(sticker_index, translations),
            DataProvider::Online {
                data,
                items_game,
                translations,
            } => {
                if let Some(sticker) = data.get_inventory_sticker(sticker_index) {
                    return Some(sticker.name.clone());
                }
                items_game.get_sticker_kit_display_name(sticker_index, translations)
            }
        }
    }

    pub fn get_music_def_display_name(&self, music_index: u32) -> Option<String> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            } => items_game.get_music_def_display_name(music_index, translations),
            DataProvider::Online {
                data,
                items_game,
                translations,
            } => {
                // Try online inventory data first
                if let Some(music_kit) = data.get_inventory_music_kit(music_index) {
                    return Some(music_kit.name.clone());
                }
                // Fallback to local data
                items_game.get_music_def_display_name(music_index, translations)
            }
        }
    }

    // Get skin rarity from online inventory data (requires weapon_id and paint_index)
    pub fn get_skin_rarity(&self, weapon_id: u32, paint_index: u32) -> Option<u32> {
        match self {
            DataProvider::Local {
                items_game,
                translations: _translations,
            } => items_game.get_paint_kit_rarity(paint_index),
            DataProvider::Online {
                data,
                items_game,
                translations: _translations,
            } => {
                // Try online inventory data first
                if let Some(skin) = data.get_inventory_skin(weapon_id, paint_index)
                    && let Some(ref rarity) = skin.rarity
                {
                    // Convert online rarity id to local rarity value
                    if let Some(value) = items_game.get_rarity_value_by_id(&rarity.id) {
                        return Some(value);
                    }
                }
                // Fallback to local data
                items_game.get_paint_kit_rarity(paint_index)
            }
        }
    }

    pub fn get_item_full_name(&self, item: &Item) -> String {
        let item_name = self.get_item_display_name(item.def_index);

        if let Some(paint_index) = item.attributes.get(&ItemAttribute::SkinPaintIndex.id())
            && let Ok(paint_id_f32) = paint_index.parse::<f32>()
        {
            let paint_id = paint_id_f32 as u32;
            match self {
                DataProvider::Local { .. } => {
                    // Local mode: combine item name and paint name
                    if let Some(paint_name) = self.get_skin_display_name(item.def_index, paint_id) {
                        return format!("{} | {}", item_name, paint_name);
                    }
                }
                DataProvider::Online { data, .. } => {
                    // Online mode: skin name is already full name (e.g., "AK-47 | Redline")
                    if let Some(skin) = data.get_inventory_skin(item.def_index, paint_id) {
                        return skin.name.clone();
                    }
                    // Fallback to local format if online data not found
                    if let Some(paint_name) = self.get_skin_display_name(item.def_index, paint_id) {
                        return format!("{} | {}", item_name, paint_name);
                    }
                }
            }
        }

        if let Some(music_index) = item.attributes.get(&ItemAttribute::MusicID.id())
            && let Ok(music_id) = music_index.parse::<u32>()
        {
            match self {
                DataProvider::Local { .. } => {
                    // Local mode: combine item name and music name
                    if let Some(music_name) = self.get_music_def_display_name(music_id) {
                        return format!("{} | {}", item_name, music_name);
                    }
                }
                DataProvider::Online { data, .. } => {
                    // Online mode: music kit name is already full name
                    if let Some(music_kit) = data.get_inventory_music_kit(music_id) {
                        return music_kit.name.clone();
                    }
                    // Fallback to local format if online data not found
                    if let Some(music_name) = self.get_music_def_display_name(music_id) {
                        return format!("{} | {}", item_name, music_name);
                    }
                }
            }
        }

        if let Some(sticker_index) = item.attributes.get(&ItemAttribute::Sticker0ID.id())
            && let Ok(sticker_id) = sticker_index.parse::<u32>()
        {
            match self {
                DataProvider::Local { .. } => {
                    if let Some(sticker_name) = self.get_sticker_kit_display_name(sticker_id) {
                        return format!("{} | {}", item_name, sticker_name);
                    }
                }
                DataProvider::Online { data, .. } => {
                    if let Some(sticker) = data.get_inventory_sticker(sticker_id) {
                        return sticker.name.clone();
                    }
                    if let Some(sticker_name) = self.get_sticker_kit_display_name(sticker_id) {
                        return format!("{} | {}", item_name, sticker_name);
                    }
                }
            }
        }

        item_name
    }

    pub fn create_item_select_list(&self) -> Vec<(String, String)> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            }
            | DataProvider::Online {
                items_game,
                translations,
                ..
            } => items_game.create_item_select_list(translations),
        }
    }

    pub fn create_weapon_case_select_list(&self) -> Vec<(String, String)> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            }
            | DataProvider::Online {
                items_game,
                translations,
                ..
            } => items_game.create_weapon_case_select_list(translations),
        }
    }

    // Create skin select list for a specific weapon (online mode only shows skins for that weapon)
    // Returns (id, name, color) where color is optional hex color string
    pub fn create_skin_select_list_for_weapon(
        &self,
        weapon_id: u32,
    ) -> Vec<(String, String, Option<String>)> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            } => items_game
                .create_paint_kit_select_list(translations)
                .into_iter()
                .map(|(id, name)| (id, name, None))
                .collect(),
            DataProvider::Online {
                data,
                items_game,
                translations,
            } => {
                // Use online inventory data to get skins for this weapon
                if let Some(ref inventory) = data.inventory
                    && let Some(skins) = inventory.skins.get(&weapon_id.to_string())
                {
                    let mut items: Vec<(String, String, Option<String>)> = skins
                        .iter()
                        .map(|(paint_index, skin)| {
                            // "null" in online data means no paint (paint_index = 0)
                            let index = if paint_index == "null" {
                                "0".to_string()
                            } else {
                                paint_index.clone()
                            };
                            let color = skin.rarity.as_ref().map(|r| r.color.clone());
                            (index, skin.name.clone(), color)
                        })
                        .collect();
                    items.sort_by_key(|(key, _, _)| key.parse::<u32>().unwrap_or(0));
                    return items;
                }
                // Fallback to local data
                items_game
                    .create_paint_kit_select_list(translations)
                    .into_iter()
                    .map(|(id, name)| (id, name, None))
                    .collect()
            }
        }
    }

    /// Every paint kit, for the cross-weapon picker option. Online names already
    /// carry the weapon prefix ("AK-47 | Redline"), so the list shows which
    /// weapon a kit normally belongs to even when it is offered for another.
    pub fn create_all_paint_kit_select_list(&self) -> Vec<(String, String, Option<String>)> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            } => items_game
                .create_paint_kit_select_list(translations)
                .into_iter()
                .map(|(id, name)| (id, name, None))
                .collect(),
            DataProvider::Online {
                data,
                items_game,
                translations,
            } => {
                let mut items: Vec<(String, String, Option<String>)> = Vec::new();
                if let Some(ref inventory) = data.inventory {
                    for skins in inventory.skins.values() {
                        for (paint_id, skin) in skins {
                            let Ok(paint_id) = paint_id.parse::<u32>() else {
                                continue;
                            };
                            if paint_id == 0 || !items_game.paint_kits.contains_key(&paint_id) {
                                continue;
                            }
                            let color = skin.rarity.as_ref().map(|rarity| rarity.color.clone());
                            items.push((paint_id.to_string(), skin.name.clone(), color));
                        }
                    }
                }
                // No usable online catalog: seed the list from the whole local
                // table, then finish it exactly like the online result below.
                if items.is_empty() {
                    items.extend(
                        items_game
                            .create_paint_kit_select_list(translations)
                            .into_iter()
                            .map(|(id, name)| (id, name, None)),
                    );
                }
                // Keep "no paint" reachable, exactly as the per-weapon list does.
                // A schema that omits kit 0 would otherwise drop it here while
                // the weapon-scoped list still maps the catalog's `null` to 0.
                let no_paint_name = items_game
                    .get_paint_kit_display_name(0, translations)
                    .unwrap_or_else(|| crate::tr!("paint-kit-none"));
                items.push(("0".to_string(), no_paint_name, None));
                // A kit normally appears under one weapon only; deduplicate
                // anyway so a shared kit is listed once.
                items.sort_by_key(|(key, _, _)| key.parse::<u32>().unwrap_or(0));
                items.dedup_by_key(|(key, _, _)| key.parse::<u32>().unwrap_or(0));
                items
            }
        }
    }

    pub fn create_all_skin_select_list(&self) -> Vec<(String, String, Option<String>)> {
        let DataProvider::Online {
            data, items_game, ..
        } = self
        else {
            return Vec::new();
        };
        let Some(inventory) = data.inventory.as_ref() else {
            return Vec::new();
        };

        let mut items = Vec::new();
        for (weapon_id, skins) in &inventory.skins {
            let Ok(weapon_id) = weapon_id.parse::<u32>() else {
                continue;
            };
            let Some(weapon) = items_game.items.get(&weapon_id) else {
                continue;
            };
            if !weapon
                .item_class
                .as_deref()
                .is_some_and(|class| class.starts_with("weapon_"))
            {
                continue;
            }
            for (paint_id, skin) in skins {
                let paint_id = if paint_id == "null" {
                    0
                } else if let Ok(paint_id) = paint_id.parse::<u32>() {
                    paint_id
                } else {
                    continue;
                };
                if paint_id == 0 || !items_game.paint_kits.contains_key(&paint_id) {
                    continue;
                }
                let color = skin.rarity.as_ref().map(|rarity| rarity.color.clone());
                items.push((format!("{weapon_id}:{paint_id}"), skin.name.clone(), color));
            }
        }
        items.sort_by_key(|(key, _, _)| {
            key.split_once(':')
                .map(|(weapon, paint)| {
                    (
                        weapon.parse::<u32>().unwrap_or(0),
                        paint.parse::<u32>().unwrap_or(0),
                    )
                })
                .unwrap_or_default()
        });
        items
    }

    pub fn create_music_def_select_list(&self) -> Vec<(String, String, Option<String>)> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            } => items_game
                .create_music_def_select_list(translations)
                .into_iter()
                .map(|(id, name)| (id, name, None))
                .collect(),
            DataProvider::Online {
                data,
                items_game,
                translations,
            } => {
                // Use online inventory data for music kits with color
                if let Some(ref inventory) = data.inventory {
                    return build_online_select_list(inventory.music_kits.iter());
                }
                // Fallback to local data
                items_game
                    .create_music_def_select_list(translations)
                    .into_iter()
                    .map(|(id, name)| (id, name, None))
                    .collect()
            }
        }
    }

    pub fn create_sticker_kit_select_list(&self) -> Vec<(String, String, Option<String>)> {
        match self {
            DataProvider::Local {
                items_game,
                translations,
            } => items_game
                .create_sticker_kit_select_list(translations)
                .into_iter()
                .map(|(id, name)| (id, name, None))
                .collect(),
            DataProvider::Online {
                data,
                items_game,
                translations,
            } => {
                // Use online inventory data for stickers with color
                if let Some(ref inventory) = data.inventory {
                    return build_online_select_list(inventory.stickers.iter());
                }
                // Fallback to local data
                items_game
                    .create_sticker_kit_select_list(translations)
                    .into_iter()
                    .map(|(id, name)| (id, name, None))
                    .collect()
            }
        }
    }
}

fn build_online_select_list<'a>(
    entries: impl Iterator<Item = (&'a String, &'a InventorySkinItem)>,
) -> Vec<(String, String, Option<String>)> {
    let mut items: Vec<(String, String, Option<String>)> = entries
        .map(|(index, item)| {
            let color = item.rarity.as_ref().map(|r| r.color.clone());
            (index.clone(), item.name.clone(), color)
        })
        .collect();
    items.sort_by_key(|(key, _, _)| key.parse::<u32>().unwrap_or(0));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{GameTranslation, IGItem, IGPaintKit};
    use crate::online_data::models::{InventoryData, InventoryRarity};
    use std::collections::HashMap;

    fn skin(name: &str) -> InventorySkinItem {
        InventorySkinItem {
            name: name.into(),
            rarity: Some(InventoryRarity {
                id: "rarity_rare".into(),
                name: "Rare".into(),
                color: "#4B69FF".into(),
            }),
            marketable: true,
            image: String::new(),
        }
    }

    fn item(item_class: &str) -> IGItem {
        IGItem {
            name: "weapon_ak47".into(),
            item_name: "#AK47".into(),
            prefab: None,
            item_class: Some(item_class.into()),
            item_type_name: None,
            inv_container_and_tools: None,
            associated_items: Vec::new(),
        }
    }

    fn paint_kit(name: &str, description: &str) -> IGPaintKit {
        IGPaintKit {
            name: name.into(),
            description_string: description.into(),
            description_tag: format!("#{description}"),
        }
    }

    fn inventory_with_skins(
        skins: HashMap<String, HashMap<String, InventorySkinItem>>,
    ) -> InventoryData {
        InventoryData {
            skins,
            crates: HashMap::new(),
            collectibles: HashMap::new(),
            stickers: HashMap::new(),
            graffiti: HashMap::new(),
            music_kits: HashMap::new(),
            keychains: HashMap::new(),
            highlights: HashMap::new(),
            agents: HashMap::new(),
            patches: HashMap::new(),
            keys: HashMap::new(),
            sticker_slabs: HashMap::new(),
            tools: HashMap::new(),
        }
    }

    #[test]
    fn global_skin_catalog_flattens_valid_weapon_paint_pairs() {
        let skins = HashMap::from([
            (
                "7".into(),
                HashMap::from([
                    ("null".into(), skin("AK-47")),
                    ("44".into(), skin("AK-47 | Redline")),
                    ("45".into(), skin("AK-47 | Blue Laminate")),
                    ("999".into(), skin("Missing Local Paint")),
                ]),
            ),
            (
                "8".into(),
                HashMap::from([("44".into(), skin("Not a weapon"))]),
            ),
            (
                "99".into(),
                HashMap::from([("44".into(), skin("Unknown weapon"))]),
            ),
        ]);
        let inventory = InventoryData {
            skins,
            crates: HashMap::new(),
            collectibles: HashMap::new(),
            stickers: HashMap::new(),
            graffiti: HashMap::new(),
            music_kits: HashMap::new(),
            keychains: HashMap::new(),
            highlights: HashMap::new(),
            agents: HashMap::new(),
            patches: HashMap::new(),
            keys: HashMap::new(),
            sticker_slabs: HashMap::new(),
            tools: HashMap::new(),
        };
        let data = Arc::new(OnlineGameData {
            inventory: Some(inventory),
        });
        let items_game = Arc::new(ItemsGame {
            items: HashMap::from([(7, item("weapon_ak47")), (8, item("sticker"))]),
            paint_kits: HashMap::from([
                (
                    44,
                    IGPaintKit {
                        name: "redline".into(),
                        description_string: "Redline".into(),
                        description_tag: "#Redline".into(),
                    },
                ),
                (
                    45,
                    IGPaintKit {
                        name: "blue_laminate".into(),
                        description_string: "Blue Laminate".into(),
                        description_tag: "#BlueLaminate".into(),
                    },
                ),
            ]),
            ..ItemsGame::default()
        });
        let online = DataProvider::Online {
            data,
            items_game: items_game.clone(),
            translations: Arc::new(GameTranslation::default()),
        };

        assert_eq!(
            online.create_all_skin_select_list(),
            vec![
                (
                    "7:44".into(),
                    "AK-47 | Redline".into(),
                    Some("#4B69FF".into())
                ),
                (
                    "7:45".into(),
                    "AK-47 | Blue Laminate".into(),
                    Some("#4B69FF".into())
                ),
            ]
        );

        let local = DataProvider::Local {
            items_game,
            translations: Arc::new(GameTranslation::default()),
        };
        assert!(local.create_all_skin_select_list().is_empty());
    }

    #[test]
    fn cross_weapon_paint_kit_list_lists_every_known_kit_once() {
        let inventory = inventory_with_skins(HashMap::from([
            (
                "7".into(),
                HashMap::from([
                    ("null".into(), skin("AK-47")),
                    ("44".into(), skin("AK-47 | Redline")),
                    ("45".into(), skin("AK-47 | Blue Laminate")),
                    // Not a paint kit in the local schema: skip it.
                    ("999".into(), skin("Missing Local Paint")),
                ]),
            ),
            (
                "8".into(),
                // The same kit listed under a second weapon must still
                // appear once.
                HashMap::from([("45".into(), skin("AK-47 | Blue Laminate"))]),
            ),
        ]));
        let items_game = Arc::new(ItemsGame {
            paint_kits: HashMap::from([
                (0, paint_kit("default", "Default")),
                (44, paint_kit("redline", "Redline")),
                (45, paint_kit("blue_laminate", "Blue Laminate")),
                // In the local schema but absent from the online catalog.
                (46, paint_kit("local_only", "Local Only")),
            ]),
            ..ItemsGame::default()
        });
        let online = DataProvider::Online {
            data: Arc::new(OnlineGameData {
                inventory: Some(inventory),
            }),
            items_game: items_game.clone(),
            translations: Arc::new(GameTranslation::default()),
        };

        assert_eq!(
            online.create_all_paint_kit_select_list(),
            vec![
                ("0".into(), "Default".into(), None),
                (
                    "44".into(),
                    "AK-47 | Redline".into(),
                    Some("#4B69FF".into())
                ),
                (
                    "45".into(),
                    "AK-47 | Blue Laminate".into(),
                    Some("#4B69FF".into())
                ),
            ]
        );

        // Offline mode has no weapon mapping at all, so it offers the whole
        // local table, which is what the picker already showed per weapon.
        let local = DataProvider::Local {
            items_game,
            translations: Arc::new(GameTranslation::default()),
        };
        assert_eq!(
            local.create_all_paint_kit_select_list(),
            vec![
                ("0".into(), "Default".into(), None),
                ("44".into(), "Redline".into(), None),
                ("45".into(), "Blue Laminate".into(), None),
                ("46".into(), "Local Only".into(), None),
            ]
        );
    }

    #[test]
    fn cross_weapon_paint_kit_list_keeps_no_paint_without_a_local_kit_zero() {
        // A configured schema may omit kit 0 entirely; the weapon-scoped list
        // still maps the catalog's `null` entry to 0, so the cross-weapon list
        // must not lose that entry.
        crate::i18n::set_language("en-US");
        let items_game = Arc::new(ItemsGame {
            paint_kits: HashMap::from([(44, paint_kit("redline", "Redline"))]),
            ..ItemsGame::default()
        });
        let online = DataProvider::Online {
            data: Arc::new(OnlineGameData {
                inventory: Some(inventory_with_skins(HashMap::from([(
                    "7".into(),
                    HashMap::from([
                        ("null".into(), skin("AK-47")),
                        ("44".into(), skin("AK-47 | Redline")),
                    ]),
                )]))),
            }),
            items_game,
            translations: Arc::new(GameTranslation::default()),
        };

        assert_eq!(
            online.create_all_paint_kit_select_list(),
            vec![
                ("0".into(), "(No paint)".into(), None),
                (
                    "44".into(),
                    "AK-47 | Redline".into(),
                    Some("#4B69FF".into())
                ),
            ]
        );
    }

    #[test]
    fn cross_weapon_paint_kit_list_keeps_no_paint_in_the_empty_catalog_fallback() {
        // Same schema, but the catalog only has entries that do not survive
        // filtering (`null` and an unknown kit). The fallback to the local table
        // must still end up with a no-paint entry, like the weapon-scoped list.
        crate::i18n::set_language("en-US");
        let items_game = Arc::new(ItemsGame {
            paint_kits: HashMap::from([(44, paint_kit("redline", "Redline"))]),
            ..ItemsGame::default()
        });
        let online = DataProvider::Online {
            data: Arc::new(OnlineGameData {
                inventory: Some(inventory_with_skins(HashMap::from([(
                    "7".into(),
                    HashMap::from([
                        ("null".into(), skin("AK-47")),
                        ("999".into(), skin("Unknown Kit")),
                    ]),
                )]))),
            }),
            items_game,
            translations: Arc::new(GameTranslation::default()),
        };

        assert_eq!(
            online.create_all_paint_kit_select_list(),
            vec![
                ("0".into(), "(No paint)".into(), None),
                ("44".into(), "Redline".into(), None),
            ]
        );
    }
}

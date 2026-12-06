use crate::inventory::vdf::VdfValue;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Bit 30 of the `inventory` field marks an item the client has not acknowledged
/// yet. The low bits carry an `UnacknowledgedType` value.
pub const INVENTORY_UNACKNOWLEDGED_MASK: u64 = 1 << 30;

/// `UnacknowledgedInvalid | (1 << 30)`, the value csgo_gc's own
/// `CreateItem(..., UnacknowledgedInvalid)` writes for a new item.
pub const INVENTORY_UNACKNOWLEDGED_INVALID: u64 = INVENTORY_UNACKNOWLEDGED_MASK;

/// Attribute csgo_gc stores custom names in. It is a `string` attribute in
/// `items_game.txt`; the legacy `custom_name` field is only read as a migration
/// fallback and is no longer written back by csgo_gc.
pub const ATTRIBUTE_CUSTOM_NAME: u32 = 111;

/// Highest file key whose composed ID is outside csgo_gc's default-item mask.
pub const MAX_OFFLINE_ITEM_ID: u64 = 0xEFFF_FFFF;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub inventory: u64,
    pub def_index: u32,
    pub level: u32,
    pub quality: u32,
    pub flags: u32,
    pub origin: u32,
    pub in_use: u32,
    pub rarity: u32,
    #[serde(default)]
    pub custom_name: Option<String>,
    #[serde(default)]
    pub attributes: HashMap<u32, String>,
    #[serde(default)]
    pub equipped_state: HashMap<u32, String>,
    /// Item keys this build does not model, preserved verbatim so saving an
    /// inventory written by a newer csgo_gc does not drop them.
    #[serde(default)]
    pub passthrough: BTreeMap<String, VdfValue>,
}

impl Item {
    /// True when bit 30 is set, i.e. the client has not acknowledged this item.
    pub fn is_unacknowledged(&self) -> bool {
        self.inventory & INVENTORY_UNACKNOWLEDGED_MASK != 0
    }

    /// The custom name as csgo_gc resolves it: attribute 111 first, then the
    /// legacy `custom_name` field.
    ///
    /// An empty attribute 111 falls back to the field, matching
    /// `GetCustomNameAttribute`, which reports an empty name as "not set" so
    /// `ReadItem` can migrate the legacy value into the attribute.
    pub fn resolved_custom_name(&self) -> Option<&str> {
        self.attributes
            .get(&ATTRIBUTE_CUSTOM_NAME)
            .map(String::as_str)
            .filter(|name| !name.is_empty())
            .or_else(|| self.custom_name.as_deref().filter(|name| !name.is_empty()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultEquip {
    pub class_id: u32,
    pub slot_id: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub default_equips: HashMap<u32, DefaultEquip>,
    /// Top-level keys this build does not model (`format_version`,
    /// `player_state`, `stats_subscription`, `seasonal_operations`,
    /// `event_favorites`, and anything a newer csgo_gc adds). Preserved
    /// verbatim: dropping them resets player level/XP, the recurring stats
    /// subscription, seasonal pass progress and favourited events.
    #[serde(default)]
    pub passthrough: BTreeMap<String, VdfValue>,
}

impl Inventory {
    /// Next unused increasing VDF item key, or `None` when the range is exhausted.
    pub fn try_next_item_id(&self) -> Option<u64> {
        let highest = self.items.iter().map(|item| item.id).max().unwrap_or(0);
        highest
            .checked_add(1)
            .filter(|&id| id <= MAX_OFFLINE_ITEM_ID)
    }

    /// Next `inventory` value for an acknowledged item. Only acknowledged
    /// items carry a sort position, so unacknowledged ones are excluded;
    /// taking the max over both would yield a meaningless `0x40000000 + n`.
    pub fn next_inventory_position(&self) -> u64 {
        self.items
            .iter()
            .filter(|item| !item.is_unacknowledged())
            .map(|item| item.inventory)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Item ids that appear more than once. csgo_gc's `AllocateItem` silently
    /// renumbers duplicates, so saving them would not round-trip.
    pub fn duplicate_item_ids(&self) -> Vec<u64> {
        let mut seen = std::collections::HashSet::new();
        let mut duplicates = Vec::new();
        for item in &self.items {
            if !seen.insert(item.id) {
                duplicates.push(item.id);
            }
        }
        duplicates.sort_unstable();
        duplicates.dedup();
        duplicates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, inventory: u64) -> Item {
        Item {
            id,
            inventory,
            ..Item::default()
        }
    }

    #[test]
    fn unacknowledged_bit_is_detected() {
        assert!(item(1, INVENTORY_UNACKNOWLEDGED_INVALID).is_unacknowledged());
        assert!(item(1, INVENTORY_UNACKNOWLEDGED_MASK | 4).is_unacknowledged());
        assert!(!item(1, 7).is_unacknowledged());
        assert!(!item(1, (1 << 29) | 3).is_unacknowledged());
    }

    #[test]
    fn next_inventory_position_ignores_unacknowledged_items() {
        let inventory = Inventory {
            items: vec![
                item(1, 5),
                item(2, 9),
                item(3, INVENTORY_UNACKNOWLEDGED_INVALID),
                item(4, INVENTORY_UNACKNOWLEDGED_MASK | 21),
            ],
            ..Inventory::default()
        };

        // 10, not 0x40000000 + 1: the unacknowledged values are flags, not positions.
        assert_eq!(inventory.next_inventory_position(), 10);
    }

    #[test]
    fn checked_item_id_stops_at_the_fork_reserved_range() {
        let inventory = Inventory {
            items: vec![item(41, 1), item(7, 2)],
            ..Inventory::default()
        };
        assert_eq!(inventory.try_next_item_id(), Some(42));
        let mut inventory = Inventory::default();
        assert_eq!(inventory.try_next_item_id(), Some(1));
        inventory.items.push(item(MAX_OFFLINE_ITEM_ID - 1, 1));
        assert_eq!(inventory.try_next_item_id(), Some(MAX_OFFLINE_ITEM_ID));
        inventory.items.push(item(MAX_OFFLINE_ITEM_ID, 1));
        assert_eq!(inventory.try_next_item_id(), None);
        inventory.items.push(item(u64::MAX, 1));
        assert_eq!(inventory.try_next_item_id(), None);
    }

    #[test]
    fn duplicate_item_ids_are_reported_once_each() {
        let inventory = Inventory {
            items: vec![item(1, 1), item(2, 2), item(1, 3), item(2, 4), item(3, 5)],
            ..Inventory::default()
        };

        assert_eq!(inventory.duplicate_item_ids(), vec![1, 2]);
    }

    #[test]
    fn custom_name_prefers_attribute_111_over_legacy_field() {
        let mut with_attribute = item(1, 1);
        with_attribute
            .attributes
            .insert(ATTRIBUTE_CUSTOM_NAME, "from-attribute".to_string());
        with_attribute.custom_name = Some("from-field".to_string());
        assert_eq!(
            with_attribute.resolved_custom_name(),
            Some("from-attribute")
        );

        let mut legacy_only = item(1, 1);
        legacy_only.custom_name = Some("from-field".to_string());
        assert_eq!(legacy_only.resolved_custom_name(), Some("from-field"));

        let mut empty_attribute = item(1, 1);
        empty_attribute
            .attributes
            .insert(ATTRIBUTE_CUSTOM_NAME, String::new());
        empty_attribute.custom_name = Some("from-field".to_string());
        assert_eq!(empty_attribute.resolved_custom_name(), Some("from-field"));

        assert_eq!(item(1, 1).resolved_custom_name(), None);
    }
}

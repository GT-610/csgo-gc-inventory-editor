use super::models::{Inventory, Item, MAX_OFFLINE_ITEM_ID};

pub const STORAGE_UNIT_DEF_INDEX: u32 = 1201;
pub const STORAGE_UNIT_CAPACITY: u32 = 1000;
pub const ATTRIBUTE_STORAGE_ITEM_COUNT: u32 = 270;
pub const ATTRIBUTE_STORAGE_MODIFIED_AT: u32 = 271;
pub const ATTRIBUTE_STORAGE_ID_LOW: u32 = 272;
pub const ATTRIBUTE_STORAGE_ID_HIGH: u32 = 273;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageReference {
    /// Upper half of the full GC ID and key in inventory.txt.
    pub storage_id: u32,
    /// Low half of the full GC ID, taken from the owning Steam account.
    pub account_id: u32,
}

#[derive(Debug, PartialEq)]
pub struct StorageUnit<'a> {
    pub item: &'a Item,
    pub items: Vec<&'a Item>,
    pub configured_count: Option<u32>,
    pub modified_at: Option<u32>,
    /// The account recorded by the contents. An empty unit has no such reference.
    pub recorded_account_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    InvalidItemId(u64),
    DuplicateItemId(u64),
    ItemNotFound(u64),
    NotStorageUnit(u64),
    NestedStorageUnit(u64),
    InvalidAttribute { item_id: u64, attribute: u32 },
    IncompleteReference(u64),
    AccountMismatch { expected: u32, actual: u32 },
    InvalidAccountId,
    MissingCounter(u64),
    CountMismatch { expected: usize, configured: u32 },
    Full,
    AlreadyStored(u64),
    NotStoredInUnit(u64),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidItemId(id) => write!(f, "Invalid offline item ID {id}"),
            Self::DuplicateItemId(id) => write!(f, "Duplicate item ID {id}"),
            Self::ItemNotFound(id) => write!(f, "Item {id} not found"),
            Self::NotStorageUnit(id) => write!(f, "Item {id} is not a Storage Unit"),
            Self::NestedStorageUnit(id) => write!(f, "Storage Unit {id} cannot be stored"),
            Self::InvalidAttribute { item_id, attribute } => {
                write!(
                    f,
                    "Item {item_id} has invalid storage attribute {attribute}"
                )
            }
            Self::IncompleteReference(id) => {
                write!(f, "Item {id} has an incomplete storage reference")
            }
            Self::AccountMismatch { expected, actual } => {
                write!(
                    f,
                    "Storage reference uses account {actual}, expected {expected}"
                )
            }
            Self::InvalidAccountId => f.write_str("A nonzero Steam account ID is required"),
            Self::MissingCounter(id) => write!(f, "Storage Unit {id} has no item count attribute"),
            Self::CountMismatch {
                expected,
                configured,
            } => {
                write!(
                    f,
                    "Storage Unit count is {configured}, but {expected} items reference it"
                )
            }
            Self::Full => f.write_str("Storage Unit has reached its capacity"),
            Self::AlreadyStored(id) => write!(f, "Item {id} is already in storage"),
            Self::NotStoredInUnit(id) => write!(f, "Item {id} is not stored in this unit"),
        }
    }
}

impl std::error::Error for StorageError {}

impl Item {
    pub fn is_storage_unit(&self) -> bool {
        self.def_index == STORAGE_UNIT_DEF_INDEX
    }

    pub fn storage_reference(&self) -> Result<Option<StorageReference>, StorageError> {
        let account_id = storage_attribute(self, ATTRIBUTE_STORAGE_ID_LOW)?;
        let storage_id = storage_attribute(self, ATTRIBUTE_STORAGE_ID_HIGH)?;
        match (account_id, storage_id) {
            (None, None) => Ok(None),
            (Some(account_id), Some(storage_id)) => {
                validate_item_id(u64::from(storage_id))?;
                Ok(Some(StorageReference {
                    account_id,
                    storage_id,
                }))
            }
            _ => Err(StorageError::IncompleteReference(self.id)),
        }
    }

    /// The destination half of a storage reference, read without parsing the
    /// account half.
    ///
    /// Scanning a unit must be able to skip items that point somewhere else
    /// before it looks at their account id, otherwise one unrelated item with a
    /// malformed account attribute would make every unit in the file unreadable.
    fn storage_destination(&self) -> Result<Option<u32>, StorageError> {
        let storage_id = storage_attribute(self, ATTRIBUTE_STORAGE_ID_HIGH)?;
        let has_account = self.attributes.contains_key(&ATTRIBUTE_STORAGE_ID_LOW);
        match (has_account, storage_id) {
            (false, None) => Ok(None),
            (true, Some(storage_id)) => Ok(Some(storage_id)),
            // Half a reference: the destination cannot be determined safely, so
            // this is an error rather than an item to skip.
            _ => Err(StorageError::IncompleteReference(self.id)),
        }
    }
}

impl Inventory {
    pub fn storage_units(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| item.is_storage_unit())
    }

    pub fn inspect_storage_unit(&self, storage_id: u64) -> Result<StorageUnit<'_>, StorageError> {
        let storage_index = self.unique_storage_index(storage_id)?;
        self.storage_unit(storage_index, None)
    }

    fn storage_unit(
        &self,
        storage_index: usize,
        required_account_id: Option<u32>,
    ) -> Result<StorageUnit<'_>, StorageError> {
        let item = &self.items[storage_index];
        let storage_id = item.id;
        if item.storage_reference()?.is_some() {
            return Err(StorageError::NestedStorageUnit(storage_id));
        }
        let mut items = Vec::new();
        let mut recorded_account_id = None;
        let mut seen = std::collections::HashSet::new();
        for candidate in &self.items {
            // Skip anything pointing at a different unit before parsing its
            // account half, so a malformed unrelated reference cannot make this
            // unit unreadable.
            match candidate.storage_destination()? {
                Some(destination) if u64::from(destination) == storage_id => {}
                Some(_) => continue,
                None => continue,
            }
            let reference = candidate
                .storage_reference()?
                .ok_or(StorageError::IncompleteReference(candidate.id))?;
            check_account(required_account_id, reference.account_id)?;
            if candidate.is_storage_unit() {
                return Err(StorageError::NestedStorageUnit(candidate.id));
            }
            validate_item_id(candidate.id)?;
            if !seen.insert(candidate.id) {
                return Err(StorageError::DuplicateItemId(candidate.id));
            }
            check_account(recorded_account_id, reference.account_id)?;
            recorded_account_id = Some(reference.account_id);
            items.push(candidate);
        }
        items.sort_unstable_by_key(|item| item.id);
        Ok(StorageUnit {
            item,
            items,
            configured_count: storage_attribute(item, ATTRIBUTE_STORAGE_ITEM_COUNT)?,
            modified_at: storage_attribute(item, ATTRIBUTE_STORAGE_MODIFIED_AT)?,
            recorded_account_id,
        })
    }

    /// Mirrors the fork's offline representation. `account_id` must come from
    /// the Steam user who opens this inventory, and `modified_at` is Unix seconds.
    /// Only an inventory loaded without parse losses should be mutated.
    pub fn deposit_into_storage(
        &mut self,
        storage_id: u64,
        item_id: u64,
        account_id: u32,
        modified_at: u32,
    ) -> Result<(), StorageError> {
        let (storage_index, item_index, count) =
            self.storage_transaction(storage_id, item_id, account_id)?;
        if self.items[item_index].storage_reference()?.is_some() {
            return Err(StorageError::AlreadyStored(item_id));
        }
        if count >= STORAGE_UNIT_CAPACITY {
            return Err(StorageError::Full);
        }

        let target = &mut self.items[item_index];
        target
            .attributes
            .insert(ATTRIBUTE_STORAGE_ID_LOW, account_id.to_string());
        target
            .attributes
            .insert(ATTRIBUTE_STORAGE_ID_HIGH, storage_id.to_string());
        target.equipped_state.clear();
        update_counter(&mut self.items[storage_index], count + 1, modified_at);
        Ok(())
    }

    /// Removes the exact reference for this Steam account. The fork preserves
    /// the item's position and does not re-equip it when withdrawn.
    pub fn withdraw_from_storage(
        &mut self,
        storage_id: u64,
        item_id: u64,
        account_id: u32,
        modified_at: u32,
    ) -> Result<(), StorageError> {
        let (storage_index, item_index, count) =
            self.storage_transaction(storage_id, item_id, account_id)?;
        if self.items[item_index].storage_reference()?
            != Some(StorageReference {
                account_id,
                storage_id: storage_id as u32,
            })
        {
            return Err(StorageError::NotStoredInUnit(item_id));
        }
        // The validated count includes the target that carries this reference.
        let target = &mut self.items[item_index];
        target.attributes.remove(&ATTRIBUTE_STORAGE_ID_LOW);
        target.attributes.remove(&ATTRIBUTE_STORAGE_ID_HIGH);
        update_counter(&mut self.items[storage_index], count - 1, modified_at);
        Ok(())
    }

    fn unique_item_index(&self, id: u64) -> Result<usize, StorageError> {
        validate_item_id(id)?;
        let mut matches = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.id == id);
        let (index, _) = matches.next().ok_or(StorageError::ItemNotFound(id))?;
        if matches.next().is_some() {
            return Err(StorageError::DuplicateItemId(id));
        }
        Ok(index)
    }

    fn unique_storage_index(&self, id: u64) -> Result<usize, StorageError> {
        let index = self.unique_item_index(id)?;
        if self.items[index].is_storage_unit() {
            Ok(index)
        } else {
            Err(StorageError::NotStorageUnit(id))
        }
    }

    fn storage_transaction(
        &self,
        storage_id: u64,
        item_id: u64,
        account_id: u32,
    ) -> Result<(usize, usize, u32), StorageError> {
        if account_id == 0 {
            return Err(StorageError::InvalidAccountId);
        }
        let item_index = self.unique_item_index(item_id)?;
        if self.items[item_index].is_storage_unit() {
            return Err(StorageError::NestedStorageUnit(item_id));
        }
        let storage_index = self.unique_storage_index(storage_id)?;
        let unit = self.storage_unit(storage_index, Some(account_id))?;
        let count = unit
            .configured_count
            .ok_or(StorageError::MissingCounter(storage_id))?;
        if unit.items.len() != count as usize {
            return Err(StorageError::CountMismatch {
                expected: unit.items.len(),
                configured: count,
            });
        }
        if count > STORAGE_UNIT_CAPACITY {
            return Err(StorageError::Full);
        }
        Ok((storage_index, item_index, count))
    }
}

fn validate_item_id(id: u64) -> Result<(), StorageError> {
    // Zero triggers allocation, and the fork reserves the top nibble 0xF of the
    // full ID for default-item encodings. The persisted ID is its upper half.
    if (1..=MAX_OFFLINE_ITEM_ID).contains(&id) {
        Ok(())
    } else {
        Err(StorageError::InvalidItemId(id))
    }
}

fn check_account(expected: Option<u32>, actual: u32) -> Result<(), StorageError> {
    if let Some(expected) = expected
        && expected != actual
    {
        return Err(StorageError::AccountMismatch { expected, actual });
    }
    Ok(())
}

fn storage_attribute(item: &Item, attribute: u32) -> Result<Option<u32>, StorageError> {
    item.attributes
        .get(&attribute)
        .map(|value| {
            value.parse().map_err(|_| StorageError::InvalidAttribute {
                item_id: item.id,
                attribute,
            })
        })
        .transpose()
}

fn update_counter(storage: &mut Item, count: u32, modified_at: u32) {
    storage
        .attributes
        .insert(ATTRIBUTE_STORAGE_ITEM_COUNT, count.to_string());
    if let Some(date) = storage.attributes.get_mut(&ATTRIBUTE_STORAGE_MODIFIED_AT) {
        *date = modified_at.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::parser::{InventoryParser, VdfInventoryParser};

    const ACCOUNT_ID: u32 = 124_243_393;
    const MODIFIED_AT: u32 = 1_700_000_123;
    const STORAGE: u64 = 42;
    const TARGET: u64 = 7;

    fn inventory() -> Inventory {
        Inventory {
            items: vec![
                Item {
                    id: STORAGE,
                    def_index: STORAGE_UNIT_DEF_INDEX,
                    attributes: [
                        (ATTRIBUTE_STORAGE_ITEM_COUNT, "0".into()),
                        (ATTRIBUTE_STORAGE_MODIFIED_AT, "1".into()),
                    ]
                    .into(),
                    ..Item::default()
                },
                Item {
                    id: TARGET,
                    def_index: 7,
                    inventory: 9,
                    attributes: [(8, "0.123456789".into())].into(),
                    equipped_state: [(2, "15".into())].into(),
                    ..Item::default()
                },
            ],
            ..Inventory::default()
        }
    }

    #[test]
    fn deposit_and_withdraw_survive_a_vdf_save_reload_cycle() {
        let mut inventory = inventory();
        assert_eq!(
            inventory
                .storage_units()
                .map(|unit| unit.id)
                .collect::<Vec<_>>(),
            vec![STORAGE]
        );
        inventory
            .deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT)
            .unwrap();
        let serialized = VdfInventoryParser.serialize(&inventory).unwrap();
        let (mut loaded, warnings) = VdfInventoryParser.parse_with_warnings(&serialized).unwrap();
        assert!(warnings.is_empty());
        let unit = loaded.inspect_storage_unit(STORAGE).unwrap();
        assert_eq!(unit.recorded_account_id, Some(ACCOUNT_ID));
        assert_eq!(unit.configured_count, Some(1));
        assert_eq!(unit.modified_at, Some(MODIFIED_AT));
        let stored = unit.items[0];
        assert_eq!(stored.id, TARGET);
        assert_eq!(
            stored.attributes[&ATTRIBUTE_STORAGE_ID_LOW],
            ACCOUNT_ID.to_string()
        );
        assert_eq!(
            stored.attributes[&ATTRIBUTE_STORAGE_ID_HIGH],
            STORAGE.to_string()
        );
        assert_eq!(stored.inventory, 9);
        assert!(stored.equipped_state.is_empty());
        assert_eq!(stored.attributes[&8], "0.123456789");
        loaded
            .withdraw_from_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT + 1)
            .unwrap();
        let unit = loaded.inspect_storage_unit(STORAGE).unwrap();
        assert!(unit.items.is_empty());
        assert_eq!(unit.configured_count, Some(0));
        assert_eq!(unit.modified_at, Some(MODIFIED_AT + 1));
        let item = loaded.items.iter().find(|item| item.id == TARGET).unwrap();
        assert_eq!(item.storage_reference().unwrap(), None);
        assert_eq!(item.inventory, 9);
        assert!(item.equipped_state.is_empty());
    }

    #[test]
    fn does_not_synthesize_missing_modification_date() {
        let mut inventory = inventory();
        inventory.items[0]
            .attributes
            .remove(&ATTRIBUTE_STORAGE_MODIFIED_AT);
        inventory
            .deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT)
            .unwrap();
        assert_eq!(
            inventory.inspect_storage_unit(STORAGE).unwrap().modified_at,
            None
        );
    }

    #[test]
    fn refuses_missing_mismatched_and_partial_metadata_without_mutating() {
        let mut inventory = inventory();
        inventory.items[0]
            .attributes
            .remove(&ATTRIBUTE_STORAGE_ITEM_COUNT);
        let before = inventory.clone();
        assert_eq!(
            inventory.deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT),
            Err(StorageError::MissingCounter(STORAGE))
        );
        assert_eq!(inventory, before);
        inventory.items[0]
            .attributes
            .insert(ATTRIBUTE_STORAGE_ITEM_COUNT, "1".into());
        let before = inventory.clone();
        assert_eq!(
            inventory.deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT),
            Err(StorageError::CountMismatch {
                expected: 0,
                configured: 1
            })
        );
        assert_eq!(inventory, before);
        inventory.items[1]
            .attributes
            .insert(ATTRIBUTE_STORAGE_ID_HIGH, STORAGE.to_string());
        let before = inventory.clone();
        assert_eq!(
            inventory.deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT),
            Err(StorageError::IncompleteReference(TARGET))
        );
        assert_eq!(inventory, before);
    }

    #[test]
    fn refuses_wrong_account_or_moving_a_storage_unit() {
        let mut inventory = inventory();
        assert_eq!(
            inventory.deposit_into_storage(STORAGE, STORAGE, ACCOUNT_ID, MODIFIED_AT),
            Err(StorageError::NestedStorageUnit(STORAGE))
        );
        inventory
            .deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT)
            .unwrap();
        let before = inventory.clone();
        assert_eq!(
            inventory.deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT),
            Err(StorageError::AlreadyStored(TARGET))
        );
        assert_eq!(
            inventory.withdraw_from_storage(STORAGE, TARGET, ACCOUNT_ID + 1, MODIFIED_AT),
            Err(StorageError::AccountMismatch {
                expected: ACCOUNT_ID + 1,
                actual: ACCOUNT_ID
            })
        );
        assert_eq!(inventory, before);
    }

    #[test]
    fn a_malformed_unrelated_reference_does_not_hide_other_units() {
        let mut inventory = inventory();
        inventory.items.extend([
            Item {
                id: 43,
                def_index: STORAGE_UNIT_DEF_INDEX,
                attributes: [
                    (ATTRIBUTE_STORAGE_ITEM_COUNT, "0".into()),
                    (ATTRIBUTE_STORAGE_MODIFIED_AT, "1".into()),
                ]
                .into(),
                ..Item::default()
            },
            // Points at unit 43 but carries an account id that is not a number.
            Item {
                id: 44,
                attributes: [
                    (ATTRIBUTE_STORAGE_ID_LOW, "not-a-number".into()),
                    (ATTRIBUTE_STORAGE_ID_HIGH, "43".into()),
                ]
                .into(),
                ..Item::default()
            },
        ]);

        // Unit 42 must still be readable even though item 44 is malformed.
        let unit = inventory.inspect_storage_unit(STORAGE).unwrap();
        assert!(unit.items.is_empty());
        // The malformed reference still belongs to unit 43, so that unit fails.
        assert_eq!(
            inventory.inspect_storage_unit(43),
            Err(StorageError::InvalidAttribute {
                item_id: 44,
                attribute: ATTRIBUTE_STORAGE_ID_LOW,
            })
        );
    }

    #[test]
    fn unrelated_storage_units_do_not_enforce_the_target_account() {
        let mut inventory = inventory();
        inventory.items.extend([
            Item {
                id: 43,
                def_index: STORAGE_UNIT_DEF_INDEX,
                attributes: [
                    (ATTRIBUTE_STORAGE_ITEM_COUNT, "1".into()),
                    (ATTRIBUTE_STORAGE_MODIFIED_AT, "1".into()),
                ]
                .into(),
                ..Item::default()
            },
            Item {
                id: 44,
                attributes: [
                    (ATTRIBUTE_STORAGE_ID_LOW, (ACCOUNT_ID + 1).to_string()),
                    (ATTRIBUTE_STORAGE_ID_HIGH, "43".into()),
                ]
                .into(),
                ..Item::default()
            },
        ]);

        inventory
            .deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT)
            .unwrap();
        assert_eq!(
            inventory
                .inspect_storage_unit(STORAGE)
                .unwrap()
                .items
                .iter()
                .map(|item| item.id)
                .collect::<Vec<_>>(),
            vec![TARGET]
        );
        assert_eq!(
            inventory
                .inspect_storage_unit(43)
                .unwrap()
                .recorded_account_id,
            Some(ACCOUNT_ID + 1)
        );
    }

    #[test]
    fn full_unit_can_only_be_withdrawn_from() {
        let mut inventory = inventory();
        for i in 0..STORAGE_UNIT_CAPACITY {
            inventory.items.push(Item {
                id: u64::from(i) + 100,
                attributes: [
                    (ATTRIBUTE_STORAGE_ID_LOW, ACCOUNT_ID.to_string()),
                    (ATTRIBUTE_STORAGE_ID_HIGH, STORAGE.to_string()),
                ]
                .into(),
                ..Item::default()
            });
        }
        inventory.items[0].attributes.insert(
            ATTRIBUTE_STORAGE_ITEM_COUNT,
            STORAGE_UNIT_CAPACITY.to_string(),
        );
        assert_eq!(
            inventory.deposit_into_storage(STORAGE, TARGET, ACCOUNT_ID, MODIFIED_AT),
            Err(StorageError::Full)
        );
        inventory
            .withdraw_from_storage(STORAGE, 100, ACCOUNT_ID, MODIFIED_AT)
            .unwrap();
        assert_eq!(
            inventory
                .inspect_storage_unit(STORAGE)
                .unwrap()
                .configured_count,
            Some(999)
        );
    }
}

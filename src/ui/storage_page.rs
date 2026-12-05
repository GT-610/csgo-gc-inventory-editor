use crate::app::CsgoInventoryEditor;
use crate::inventory::Item;
use crate::inventory::storage::{STORAGE_UNIT_CAPACITY, StorageError, StorageUnit};
use crate::tr;
use iced::widget::{button, column, pick_list, row, scrollable, text, text_input};
use iced::{Element, Fill};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

const ITEMS_PER_PAGE: usize = 40;

#[derive(Debug, Clone)]
pub(crate) enum StorageMessage {
    SelectUnit(u64),
    Account(u64, String),
    Search(String),
    ContentsPage(usize),
    AvailablePage(usize),
    Transfer { unit: u64, item: u64, deposit: bool },
}

#[derive(Default)]
pub(crate) struct StorageView {
    selected_id: Option<u64>,
    account_override: Option<(u64, String)>,
    search: String,
    contents_page: usize,
    available_page: usize,
}

impl StorageView {
    pub(crate) fn update(
        &mut self,
        state: &mut CsgoInventoryEditor,
        message: StorageMessage,
    ) -> bool {
        match message {
            StorageMessage::SelectUnit(id) => {
                self.selected_id = Some(id);
                self.account_override = None;
                self.contents_page = 0;
                self.available_page = 0;
                state.status_message = None;
            }
            StorageMessage::Account(unit, value) => self.account_override = Some((unit, value)),
            StorageMessage::Search(query) => {
                self.search = query;
                self.available_page = 0;
            }
            StorageMessage::ContentsPage(page) => self.contents_page = page,
            StorageMessage::AvailablePage(page) => self.available_page = page,
            StorageMessage::Transfer {
                unit,
                item,
                deposit,
            } => match self.transfer(state, unit, item, deposit) {
                Ok(account) => {
                    self.account_override = Some((unit, account.to_string()));
                    state.status_message = Some(tr!("save-success"));
                    return true;
                }
                Err(error) => state.status_message = Some(error),
            },
        }
        false
    }

    pub(crate) fn view<'a>(
        &'a self,
        state: &'a CsgoInventoryEditor,
    ) -> Element<'a, StorageMessage> {
        let mut units: Vec<_> = state
            .inventory
            .storage_units()
            .map(|item| UnitChoice {
                id: item.id,
                label: item_label(state, item),
            })
            .collect();
        units.sort_unstable_by_key(|unit| unit.id);
        let selected = units.iter().find(|unit| Some(unit.id) == self.selected_id);
        let Some(selected) = selected.or_else(|| units.first()).cloned() else {
            return text(tr!("storage-no-units")).into();
        };
        let unit_id = selected.id;
        let picker = pick_list(units, Some(selected), |unit| {
            StorageMessage::SelectUnit(unit.id)
        })
        .placeholder(tr!("storage-pick-unit"));
        let mut page = column![picker].spacing(12).width(Fill).height(Fill);
        let editable = state.can_edit_inventory();
        if !editable {
            let key = if state.is_live_rcon() {
                "readonly-rcon-message"
            } else {
                "inventory-read-only"
            };
            page = page.push(text(tr!(key)));
        }
        let unit = match state.inventory.inspect_storage_unit(unit_id) {
            Ok(unit) => unit,
            Err(error) => return page.push(text(error.to_string())).into(),
        };
        let count = unit.items.len();
        let count_matches = unit.configured_count.is_some_and(|saved_count| {
            saved_count as usize == count && saved_count <= STORAGE_UNIT_CAPACITY
        });
        let account = self.account_text(&unit);
        let valid_account = parse_account(&account).is_some();
        let can_transfer = editable && valid_account && count_matches;
        if editable {
            page = page.push(text(tr!("storage-file-note")).size(14)).push(
                row![
                    text(tr!("storage-account")),
                    text_input("", &account)
                        .on_input(move |value| StorageMessage::Account(unit_id, value))
                        .width(155),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center),
            );
            if !valid_account {
                page = page.push(text(tr!("storage-account-invalid")).size(14));
            }
        }
        if !count_matches {
            page = page.push(text(tr!("storage-invalid-count")).size(14));
        }
        let stored = column![
            text(format!(
                "{}   {count}/{STORAGE_UNIT_CAPACITY}",
                tr!("storage-contents")
            ))
            .size(19),
            item_list(
                state,
                &unit.items,
                unit_id,
                ListKind::Stored,
                self.contents_page,
                can_transfer
            ),
        ]
        .spacing(6)
        .width(Fill)
        .height(Fill);
        if !editable {
            return page.push(stored).into();
        }

        let query = self.search.trim().to_lowercase();
        let candidates: Vec<_> = state
            .get_sorted_inventory_indices()
            .iter()
            .map(|&index| &state.inventory.items[index])
            .filter(|item| !item.is_storage_unit() && item.storage_reference() == Ok(None))
            .filter(|item| query.is_empty() || item_matches(state, item, &query))
            .collect();
        let can_deposit = can_transfer && count < STORAGE_UNIT_CAPACITY as usize;
        let available = column![
            text(tr!("storage-available")).size(19),
            text_input(&tr!("search"), &self.search).on_input(StorageMessage::Search),
            item_list(
                state,
                &candidates,
                unit_id,
                ListKind::Available,
                self.available_page,
                can_deposit
            ),
        ]
        .spacing(6)
        .width(Fill)
        .height(Fill);
        page.push(row![stored, available].spacing(16).height(Fill))
            .into()
    }

    fn account_text(&self, unit: &StorageUnit<'_>) -> String {
        if let Some((id, value)) = &self.account_override
            && *id == unit.item.id
        {
            return value.clone();
        }
        unit.recorded_account_id
            .map(|account| account.to_string())
            .unwrap_or_default()
    }

    fn transfer(
        &self,
        state: &mut CsgoInventoryEditor,
        unit_id: u64,
        item_id: u64,
        deposit: bool,
    ) -> Result<u32, String> {
        if !state.can_edit_inventory() {
            return Err(tr!("inventory-read-only"));
        }
        let unit = state
            .inventory
            .inspect_storage_unit(unit_id)
            .map_err(|error| error.to_string())?;
        let account = parse_account(&self.account_text(&unit))
            .ok_or_else(|| tr!("storage-account-invalid"))?;
        let modified_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|time| u32::try_from(time.as_secs()).ok())
            .ok_or_else(|| tr!("storage-clock-invalid"))?;
        transfer_and_save(
            state,
            unit_id,
            item_id,
            deposit,
            account,
            modified_at,
            CsgoInventoryEditor::save_inventory,
        )?;
        Ok(account)
    }
}

fn parse_account(value: &str) -> Option<u32> {
    value.trim().parse::<u32>().ok().filter(|&id| id != 0)
}

fn transfer_and_save(
    state: &mut CsgoInventoryEditor,
    unit_id: u64,
    item_id: u64,
    deposit: bool,
    account: u32,
    modified_at: u32,
    save: impl FnOnce(&mut CsgoInventoryEditor) -> Result<(), String>,
) -> Result<(), String> {
    let backup = |id| {
        state
            .inventory
            .items
            .iter()
            .enumerate()
            .find(|(_, item)| item.id == id)
            .map(|(index, item)| (index, item.clone()))
            .ok_or_else(|| StorageError::ItemNotFound(id).to_string())
    };
    let originals = [backup(unit_id)?, backup(item_id)?];
    let transfer = if deposit {
        state
            .inventory
            .deposit_into_storage(unit_id, item_id, account, modified_at)
    } else {
        state
            .inventory
            .withdraw_from_storage(unit_id, item_id, account, modified_at)
    };
    transfer.map_err(|error| error.to_string())?;

    if let Err(error) = save(state) {
        for (index, original) in originals {
            state.inventory.items[index] = original;
        }
        return Err(error);
    }

    Ok(())
}

#[derive(Clone, PartialEq)]
struct UnitChoice {
    id: u64,
    label: String,
}

impl fmt::Display for UnitChoice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

fn local_name(state: &CsgoInventoryEditor, item: &Item) -> String {
    state
        .items_game
        .get_item_full_name(item, &state.translations)
}

fn item_label(state: &CsgoInventoryEditor, item: &Item) -> String {
    let name = local_name(state, item);
    match item.resolved_custom_name() {
        Some(custom) => format!("#{} · {name} · {custom}", item.id),
        None => format!("#{} · {name}", item.id),
    }
}

fn item_matches(state: &CsgoInventoryEditor, item: &Item, query: &str) -> bool {
    item.id.to_string().contains(query)
        || item.def_index.to_string().contains(query)
        || local_name(state, item).to_lowercase().contains(query)
        || item
            .resolved_custom_name()
            .is_some_and(|name| name.to_lowercase().contains(query))
}

enum ListKind {
    Stored,
    Available,
}

fn item_list<'a>(
    state: &CsgoInventoryEditor,
    items: &[&Item],
    unit_id: u64,
    kind: ListKind,
    page: usize,
    can_transfer: bool,
) -> Element<'a, StorageMessage> {
    type ChangePage = fn(usize) -> StorageMessage;
    let (empty, action, page_message, deposit): (&str, &str, ChangePage, bool) = match kind {
        ListKind::Stored => (
            "storage-contents-empty",
            "storage-withdraw",
            StorageMessage::ContentsPage,
            false,
        ),
        ListKind::Available => (
            "storage-no-matches",
            "storage-deposit",
            StorageMessage::AvailablePage,
            true,
        ),
    };
    if items.is_empty() {
        return text(tr!(empty)).into();
    }
    let last = (items.len() - 1) / ITEMS_PER_PAGE;
    let page = page.min(last);
    let start = page * ITEMS_PER_PAGE;
    let end = (start + ITEMS_PER_PAGE).min(items.len());
    let lines = items[start..end].iter().map(|item| {
        row![
            text(item_label(state, item)).width(Fill),
            button(text(tr!(action)))
                .style(button::secondary)
                .on_press_maybe(can_transfer.then_some(StorageMessage::Transfer {
                    unit: unit_id,
                    item: item.id,
                    deposit
                }),),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center)
        .into()
    });
    let mut content = column![scrollable(column(lines).spacing(4)).height(Fill)]
        .spacing(6)
        .height(Fill);
    if last > 0 {
        content = content.push(
            row![
                button(text(tr!("previous-page")))
                    .on_press_maybe((page > 0).then(|| page_message(page - 1))),
                text(format!("{} / {}", page + 1, last + 1)),
                button(text(tr!("next-page")))
                    .on_press_maybe((page < last).then(|| page_message(page + 1))),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        );
    }
    content.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::storage::{
        ATTRIBUTE_STORAGE_ITEM_COUNT, ATTRIBUTE_STORAGE_MODIFIED_AT, STORAGE_UNIT_DEF_INDEX,
    };

    #[test]
    fn failed_save_restores_both_items() {
        let mut state = CsgoInventoryEditor::default();
        state.inventory.items = vec![
            Item {
                id: 1,
                def_index: STORAGE_UNIT_DEF_INDEX,
                attributes: [
                    (ATTRIBUTE_STORAGE_ITEM_COUNT, "0".into()),
                    (ATTRIBUTE_STORAGE_MODIFIED_AT, "1".into()),
                ]
                .into(),
                ..Item::default()
            },
            Item {
                id: 2,
                equipped_state: [(2, "15".into())].into(),
                ..Item::default()
            },
        ];
        let original = state.inventory.items.clone();
        let result = transfer_and_save(&mut state, 1, 2, true, 123, 1_700_000_000, |state| {
            let stored = state.inventory.inspect_storage_unit(1).unwrap();
            assert_eq!(stored.items.len(), 1);
            assert!(stored.items[0].equipped_state.is_empty());
            Err("simulated write failure".into())
        });
        assert_eq!(result, Err("simulated write failure".into()));
        assert_eq!(state.inventory.items, original);
    }
}

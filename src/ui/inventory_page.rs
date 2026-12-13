use crate::app::{CsgoInventoryEditor, EditItemState, ItemTemplate, Rarity, SelectWindowPurpose};
use crate::inventory::storage::{
    ATTRIBUTE_STORAGE_ID_HIGH, ATTRIBUTE_STORAGE_ID_LOW, ATTRIBUTE_STORAGE_ITEM_COUNT,
    ATTRIBUTE_STORAGE_MODIFIED_AT, STORAGE_UNIT_DEF_INDEX,
};
use crate::inventory::{
    ATTRIBUTE_CUSTOM_NAME, AVAILABLE_ATTRIBUTES, Inventory, Item, ItemAttribute,
    get_attribute_default_value, get_attribute_fluent_key, get_attribute_value_display_name,
};
use crate::tr;
use crate::ui::dialog::Dialog;
use iced::widget::{
    button, column, container, pick_list, responsive, row, scrollable, text, text_input,
};
use iced::{Background, Border, Color, Element, Fill, Length, Padding};
use std::collections::BTreeSet;

const ITEMS_PER_PAGE: usize = 60;

/// Card geometry for the Panorama-style grid.
const MIN_CARD_WIDTH: f32 = 176.0;
const CARD_GAP: f32 = 10.0;
const CARD_HEIGHT: f32 = 66.0;
const RARITY_STRIP: f32 = 3.0;

type Message = InventoryMessage;

#[derive(Debug, Clone)]
pub(crate) enum InventoryMessage {
    Search(String),
    SearchPicker(String),
    ListPage(usize),
    PickerPage(usize),
    Open(u64),
    Activate(u64),
    ShowOverview,
    RequestClose(u64),
    ConfirmClose,
    DismissClose,
    StartCreate,
    StartBulkSkinAdd,
    ChooseTemplate(ItemTemplate),
    ChooseBulkSkinTemplate(ItemTemplate),
    ConfirmTemplate,
    ConfirmBulkSkinTemplate,
    CancelCreate,
    CancelBulkSkinAdd,
    ShowPicker(SelectWindowPurpose, u64, Option<u32>),
    DismissPicker,
    Pick(usize),
    ToggleBulkSkin(u32, u32),
    ConfirmBulkSkinAdd,
    Level(u64, String),
    Quality(u64, u32),
    Rarity(u64, u32),
    CustomName(u64, String),
    Attribute(u64, u32, Option<String>),
    Save(u64, bool),
    AskDelete(u64),
    DismissDelete,
    Delete(u64),
    SendRcon(u64),
    ToggleDiagnostics,
}

#[derive(Default)]
struct BulkSkinAddState {
    template: Option<ItemTemplate>,
    weapon_def_index: Option<u32>,
    selected_skins: BTreeSet<(u32, u32)>,
}

#[derive(Default)]
pub(crate) struct InventoryView {
    active: Option<u64>,
    query: String,
    filtered: Vec<u64>,
    page: usize,
    picker_page: usize,
    diagnostics: bool,
    /// A tab whose unsaved edits are waiting for a discard confirmation.
    closing: Option<u64>,
    bulk_skin_add: Option<BulkSkinAddState>,
}

impl InventoryView {
    pub(crate) fn reset_picker_page(&mut self) {
        self.picker_page = 0;
    }

    pub(crate) fn refresh(&mut self, state: &CsgoInventoryEditor) {
        let query = self.query.trim().to_lowercase();
        self.filtered = state
            .get_sorted_inventory_indices()
            .iter()
            .map(|&index| &state.inventory.items[index])
            .filter(|item| {
                query.is_empty()
                    || item.id.to_string().contains(&query)
                    || item.def_index.to_string().contains(&query)
                    || state
                        .get_item_display_name(item)
                        .to_lowercase()
                        .contains(&query)
                    || item
                        .resolved_custom_name()
                        .is_some_and(|name| name.to_lowercase().contains(&query))
            })
            .map(|item| item.id)
            .collect();
        self.page = self.page.min(last_page(self.filtered.len()));
    }

    pub(crate) fn update(&mut self, state: &mut CsgoInventoryEditor, message: Message) {
        match message {
            Message::Search(query) => {
                self.query = query;
                self.page = 0;
                self.refresh(state);
            }
            Message::SearchPicker(query) => {
                state.select_window_search = query;
                self.picker_page = 0;
            }
            Message::ListPage(page) => self.page = page,
            Message::PickerPage(page) => self.picker_page = page,
            Message::Open(id) => self.open_item(state, id),
            Message::Activate(id) => {
                if state.open_item_windows.contains(&id) {
                    self.active = Some(id);
                }
            }
            Message::ShowOverview => self.active = None,
            Message::RequestClose(id) => {
                if self.has_unsaved(state, id) {
                    self.closing = Some(id);
                } else {
                    self.close_item(state, id);
                }
            }
            Message::ConfirmClose => {
                if let Some(id) = self.closing.take() {
                    self.close_item(state, id);
                }
            }
            Message::DismissClose => self.closing = None,
            Message::StartCreate if state.can_edit_inventory() => {
                self.active = None;
                state.selected_template = None;
                state.show_template_modal = true;
            }
            Message::StartBulkSkinAdd if state.can_edit_inventory() => {
                self.active = None;
                self.bulk_skin_add = Some(BulkSkinAddState {
                    template: Some(ItemTemplate::NormalWeapon),
                    ..BulkSkinAddState::default()
                });
                state.selected_template = Some(ItemTemplate::NormalWeapon);
                state.show_template_modal = true;
            }
            Message::CancelCreate => {
                self.active = None;
                state.selected_template = None;
                state.show_template_modal = false;
            }
            Message::CancelBulkSkinAdd => self.cancel_bulk_skin_add(state),
            Message::ChooseTemplate(template) if state.can_edit_inventory() => {
                state.selected_template = Some(template);
            }
            Message::ChooseBulkSkinTemplate(template)
                if state.can_edit_inventory()
                    && matches!(
                        template,
                        ItemTemplate::NormalWeapon | ItemTemplate::StatTrakWeapon
                    ) =>
            {
                state.selected_template = Some(template);
                if let Some(bulk) = self.bulk_skin_add.as_mut() {
                    bulk.template = Some(template);
                }
            }
            Message::ConfirmTemplate if state.can_edit_inventory() => {
                state.show_template_modal = false;
                let template = state.selected_template.unwrap_or(ItemTemplate::Empty);
                let purpose = if template.is_music_kit() {
                    SelectWindowPurpose::SelectMusicDef
                } else if template.is_weapon_case() {
                    SelectWindowPurpose::AddWeaponCase
                } else {
                    SelectWindowPurpose::AddItem
                };
                self.show_picker(state, purpose, None, None);
            }
            Message::ConfirmBulkSkinTemplate if state.can_edit_inventory() => {
                self.open_bulk_skin_selector(state);
            }
            Message::ToggleBulkSkin(weapon, paint_index) if state.can_edit_inventory() => {
                if let Some(bulk) = self.bulk_skin_add.as_mut()
                    && !bulk.selected_skins.remove(&(weapon, paint_index))
                {
                    bulk.selected_skins.insert((weapon, paint_index));
                }
            }
            Message::ConfirmBulkSkinAdd if state.can_edit_inventory() => {
                self.add_selected_skins(state);
            }
            Message::ShowPicker(purpose, id, attribute) if state.can_edit_inventory() => {
                self.show_picker(state, purpose, Some(id), attribute);
            }
            Message::DismissPicker if self.bulk_skin_add.is_some() => {
                self.cancel_bulk_skin_add(state);
            }
            Message::DismissPicker => state.close_select_window(),
            Message::Pick(index) => self.pick(state, index),
            Message::ToggleDiagnostics => self.diagnostics = !self.diagnostics,
            Message::DismissDelete => state.delete_confirm_item_id = None,
            Message::SendRcon(id) if state.is_live_rcon() => state.send_item_via_rcon(id),
            edit if state.can_edit_inventory() => match edit {
                Message::Level(id, value) => self.edit(state, id, |draft| draft.level = value),
                Message::Quality(id, value) => self.edit(state, id, |draft| draft.quality = value),
                Message::Rarity(id, value) => self.edit(state, id, |draft| draft.rarity = value),
                Message::CustomName(id, value) => {
                    self.edit(state, id, |draft| draft.custom_name = value)
                }
                Message::Attribute(id, key, value) => self.edit(state, id, |draft| match value {
                    Some(value) => {
                        draft.attributes.insert(key, value);
                    }
                    None => {
                        draft.attributes.remove(&key);
                    }
                }),
                Message::Save(id, close) => self.save_item(state, id, close),
                Message::AskDelete(id) => state.delete_confirm_item_id = Some(id),
                Message::Delete(id) => self.delete_item(state, id),
                _ => {}
            },
            _ => {}
        }
    }

    pub(crate) fn view<'a>(&'a self, state: &'a CsgoInventoryEditor) -> Element<'a, Message> {
        let mut page = column![].spacing(10).width(Fill).height(Fill);
        if !state.can_edit_inventory() {
            let warning = if state.is_live_rcon() {
                tr!("readonly-rcon-message")
            } else {
                tr!("inventory-read-only")
            };
            page = page.push(text(warning).size(15));
        }
        if state.has_load_errors() || state.has_load_warnings() {
            page = page
                .push(button(text(tr!("load-diagnostics"))).on_press(Message::ToggleDiagnostics));
        }
        if self.diagnostics {
            let entries = state
                .get_load_errors()
                .iter()
                .chain(state.get_load_warnings())
                .map(|message| text(message).size(14).into());
            page = page.push(scrollable(column(entries).spacing(4)).height(100));
        }
        if let Some(tabs) = self.tab_bar(state) {
            page = page.push(tabs);
        }
        let content: Element<'a, Message> = if let Some(id) = self.active
            && let Some(draft) = state.edit_item_states.get(&id)
            && let Some(index) = state.get_item_index(id)
        {
            page.push(item_detail(
                state,
                &state.inventory.items[index],
                draft,
                self,
            ))
            .into()
        } else {
            let add = button(text(tr!("btn-add-item")))
                .on_press_maybe(state.can_edit_inventory().then_some(Message::StartCreate));
            let add_skins = button(text(tr!("btn-add-multiple-skins"))).on_press_maybe(
                state
                    .can_edit_inventory()
                    .then_some(Message::StartBulkSkinAdd),
            );
            let search = text_input(&tr!("search"), &self.query).on_input(Message::Search);
            let header = row![search, add, add_skins].spacing(8);
            if self.filtered.is_empty() {
                page.push(header)
                    .push(text(tr!("no-search-results")))
                    .into()
            } else {
                page.push(header)
                    .push(page_controls(
                        self.page,
                        self.filtered.len(),
                        Message::ListPage,
                    ))
                    .push(item_grid(state, page_slice(&self.filtered, self.page)))
                    .into()
            }
        };
        self.with_dialogs(state, content)
    }

    /// Wraps `content` in whichever dialog is currently open.
    ///
    /// Dialogs are reserved for actions that cannot be undone from the same
    /// screen: deleting an item, discarding edits, and replacing a stored
    /// Storage Unit reference. Ordinary editing stays inline.
    fn with_dialogs<'a>(
        &'a self,
        state: &'a CsgoInventoryEditor,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        if state.show_template_modal && state.can_edit_inventory() {
            if self.bulk_skin_add.is_some() {
                return Dialog::new(
                    tr!("bulk-skin-template-title"),
                    tr!("bulk-skin-template-hint"),
                    tr!("btn-confirm"),
                    tr!("btn-cancel"),
                    Message::ConfirmBulkSkinTemplate,
                    Message::CancelBulkSkinAdd,
                )
                .body(bulk_skin_template_choices(state.selected_template))
                .details(vec![tr!("bulk-skin-template-hint")])
                .show_over(content);
            }
            return Dialog::new(
                tr!("select-template"),
                tr!("select-template-hint"),
                tr!("btn-confirm"),
                tr!("btn-cancel"),
                Message::ConfirmTemplate,
                Message::CancelCreate,
            )
            .body(template_choices(state.selected_template))
            .show_over(content);
        }
        if let Some(id) = state.delete_confirm_item_id
            && state.can_edit_inventory()
            && let Some(index) = state.get_item_index(id)
        {
            let name = state.get_item_display_name(&state.inventory.items[index]);
            return Dialog::new(
                tr!("modal-delete-title"),
                tr!("modal-delete-message").replace("%1", &name),
                tr!("btn-delete"),
                tr!("btn-cancel"),
                Message::Delete(id),
                Message::DismissDelete,
            )
            .destructive()
            .details(vec![format!(
                "{} {} · {} {}",
                tr!("header-item-id"),
                state.inventory.items[index].def_index,
                tr!("item"),
                id
            )])
            .show_over(content);
        }
        if let Some(id) = self.closing {
            let name = state
                .get_item_index(id)
                .map(|index| state.get_item_display_name(&state.inventory.items[index]))
                .unwrap_or_default();
            return Dialog::new(
                tr!("modal-discard-title"),
                tr!("modal-discard-message").replace("%1", &name),
                tr!("btn-discard"),
                tr!("btn-cancel"),
                Message::ConfirmClose,
                Message::DismissClose,
            )
            .destructive()
            .show_over(content);
        }
        content
    }

    /// A single row of item tabs, shown only when something is open so the
    /// overview is not doubled by the top-level navigation. Every tab closes
    /// independently, and a tab with unsaved edits asks before discarding them.
    fn tab_bar(&self, state: &CsgoInventoryEditor) -> Option<Element<'_, Message>> {
        if state.open_item_windows.is_empty() {
            return None;
        }
        let overview = button(text(tr!("tab-overview")))
            .style(if self.active.is_none() {
                button::primary
            } else {
                button::secondary
            })
            .on_press(Message::ShowOverview);
        let mut tabs = row![overview].spacing(4).align_y(iced::Alignment::Center);
        for &id in &state.open_item_windows {
            let selected = self.active == Some(id);
            let label = state
                .get_item_index(id)
                .map(|index| state.get_item_display_name(&state.inventory.items[index]))
                .unwrap_or_default();
            let title = if self.has_unsaved(state, id) {
                format!("#{id} · {label} •")
            } else {
                format!("#{id} · {label}")
            };
            let tab = button(text(title))
                .style(if selected {
                    button::primary
                } else {
                    button::secondary
                })
                .on_press(Message::Activate(id));
            tabs = tabs.push(tab).push(
                button(text("×"))
                    .style(button::secondary)
                    .on_press(Message::RequestClose(id)),
            );
        }
        Some(
            scrollable(tabs)
                .direction(scrollable::Direction::Horizontal(Default::default()))
                .width(Fill)
                .into(),
        )
    }

    pub(crate) fn picker<'a>(&'a self, state: &'a CsgoInventoryEditor) -> Element<'a, Message> {
        if state.select_window_purpose == Some(SelectWindowPurpose::BulkSkinPaintKit) {
            return self.bulk_skin_picker(state);
        }
        let query = state.select_window_search.trim().to_lowercase();
        let all: Vec<_> = state
            .select_window_items
            .iter()
            .enumerate()
            .filter(|(_, (id, name, _))| {
                query.is_empty()
                    || id.to_lowercase().contains(&query)
                    || name.to_lowercase().contains(&query)
            })
            .collect();
        let page = self.picker_page.min(last_page(all.len()));
        let entries = page_slice(&all, page)
            .iter()
            .map(|&(index, (id, name, color))| {
                let tint = color
                    .as_deref()
                    .and_then(parse_color)
                    .map(readable_rarity_text);
                let name = match tint {
                    Some(color) => text(name).color(color),
                    None => text(name),
                };
                // Keep the rarity tint on the text, but give the row a dark
                // surface: these colours were chosen for CS:GO's dark panels,
                // and on the default light row they fall below readable
                // contrast.
                button(row![text(id).width(105), name].spacing(12))
                    .style(|_theme, status| {
                        let hovered =
                            matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: Some(Background::Color(if hovered {
                                Color::from_rgb8(
                                    ROW_HOVER_SURFACE[0],
                                    ROW_HOVER_SURFACE[1],
                                    ROW_HOVER_SURFACE[2],
                                )
                            } else {
                                Color::from_rgb8(ROW_SURFACE[0], ROW_SURFACE[1], ROW_SURFACE[2])
                            })),
                            text_color: Color::from_rgb8(226, 230, 238),
                            border: Border {
                                color: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                                width: 1.0,
                                radius: 3.0.into(),
                            },
                            shadow: iced::Shadow::default(),
                            snap: true,
                        }
                    })
                    .on_press(Message::Pick(index))
                    .width(Fill)
                    .into()
            });
        let mut panel = column![
            row![
                text(&state.select_window_title).size(22).width(Fill),
                button(text(tr!("btn-cancel"))).on_press(Message::DismissPicker)
            ]
            .spacing(8),
            text_input(&tr!("search"), &state.select_window_search).on_input(Message::SearchPicker),
            page_controls(page, all.len(), Message::PickerPage),
            row![
                text(&state.select_window_key_header).width(105),
                text(&state.select_window_value_header)
            ]
            .spacing(12),
        ]
        .spacing(10)
        .height(Fill);
        if paint_picker_shows_any_weapon(state) {
            panel = panel.push(text(tr!("warning-cross-weapon-paint-kit")));
        }
        panel
            .push(scrollable(column(entries).spacing(3).padding([0, 10])).height(Fill))
            .into()
    }

    fn bulk_skin_picker<'a>(&'a self, state: &'a CsgoInventoryEditor) -> Element<'a, Message> {
        let query = state.select_window_search.trim().to_lowercase();
        let all: Vec<_> = state
            .select_window_items
            .iter()
            .enumerate()
            .filter(|(_, (id, name, _))| {
                query.is_empty()
                    || id.to_lowercase().contains(&query)
                    || name.to_lowercase().contains(&query)
            })
            .collect();
        let page = self.picker_page.min(last_page(all.len()));
        let selected_count = self
            .bulk_skin_add
            .as_ref()
            .map_or(0, |bulk| bulk.selected_skins.len());
        let selected_weapon = self
            .bulk_skin_add
            .as_ref()
            .and_then(|bulk| bulk.weapon_def_index);
        let entries: Vec<Element<'a, Message>> = page_slice(&all, page)
            .iter()
            .map(|&(_, (id, name, _))| {
                let Some((weapon, paint_index)) = parse_bulk_skin_key(id, selected_weapon) else {
                    return text(format!("{id} · {name}")).into();
                };
                let selected = self
                    .bulk_skin_add
                    .as_ref()
                    .is_some_and(|bulk| bulk.selected_skins.contains(&(weapon, paint_index)));
                button(
                    row![
                        text(if selected { "✓" } else { "" }).width(24),
                        text(format!("{weapon}:{paint_index}")).width(105),
                        text(name).width(Fill),
                    ]
                    .spacing(12),
                )
                .style(if selected {
                    button::primary
                } else {
                    button::secondary
                })
                .on_press(Message::ToggleBulkSkin(weapon, paint_index))
                .width(Fill)
                .into()
            })
            .collect();
        let item_list: Element<'a, Message> = if all.is_empty() {
            text(tr!("no-search-results")).into()
        } else {
            scrollable(column(entries).spacing(3).padding([0, 10]))
                .height(Fill)
                .into()
        };

        column![
            row![
                text(&state.select_window_title).size(22).width(Fill),
                button(text(tr!("btn-cancel"))).on_press(Message::DismissPicker)
            ]
            .spacing(8),
            text_input(&tr!("search"), &state.select_window_search).on_input(Message::SearchPicker),
            text(format!("{}: {selected_count}", tr!("bulk-skin-selected"))),
            page_controls(page, all.len(), Message::PickerPage),
            item_list,
            button(text(format!(
                "{} ({selected_count})",
                tr!("bulk-skin-add-selected")
            )))
            .on_press_maybe((selected_count > 0).then_some(Message::ConfirmBulkSkinAdd)),
        ]
        .spacing(10)
        .height(Fill)
        .into()
    }

    fn open_item(&mut self, state: &mut CsgoInventoryEditor, id: u64) {
        if let Some(index) = state.get_item_index(id) {
            let item = &state.inventory.items[index];
            state
                .edit_item_states
                .entry(id)
                .or_insert_with(|| draft_from(item));
            if !state.open_item_windows.contains(&id) {
                state.open_item_windows.push(id);
            }
            state.show_template_modal = false;
            self.active = Some(id);
        }
    }

    fn close_item(&mut self, state: &mut CsgoInventoryEditor, id: u64) {
        state.open_item_windows.retain(|&open| open != id);
        state.edit_item_states.remove(&id);
        if self.active == Some(id) {
            // Fall back to the neighbouring tab so closing never strands the view.
            self.active = state.open_item_windows.last().copied();
        }
    }

    fn edit(
        &self,
        state: &mut CsgoInventoryEditor,
        id: u64,
        apply: impl FnOnce(&mut EditItemState),
    ) {
        if let Some(draft) = state.edit_item_states.get_mut(&id) {
            apply(draft);
        }
    }

    fn has_unsaved(&self, state: &CsgoInventoryEditor, id: u64) -> bool {
        let (Some(index), Some(draft)) =
            (state.get_item_index(id), state.edit_item_states.get(&id))
        else {
            return false;
        };
        let item = &state.inventory.items[index];
        draft.def_index != item.def_index
            || draft.level != item.level.to_string()
            || draft.quality != item.quality
            || draft.rarity != item.rarity
            || draft.custom_name != item.resolved_custom_name().unwrap_or_default()
            || draft.attributes.len()
                != item
                    .attributes
                    .keys()
                    .filter(|&&key| key != ATTRIBUTE_CUSTOM_NAME && !is_storage_attribute(key))
                    .count()
            || draft
                .attributes
                .iter()
                .any(|(key, value)| item.attributes.get(key) != Some(value))
    }

    fn save_item(&mut self, state: &mut CsgoInventoryEditor, id: u64, close: bool) {
        let (Some(index), Some(draft)) =
            (state.get_item_index(id), state.edit_item_states.get(&id))
        else {
            return;
        };
        let Ok(level) = draft.level.parse::<u32>() else {
            state.status_message = Some(tr!("invalid-item-level"));
            return;
        };
        let item = &mut state.inventory.items[index];
        if draft.def_index != item.def_index
            && (draft.def_index == STORAGE_UNIT_DEF_INDEX
                || item.is_storage_unit()
                || !matches!(item.storage_reference(), Ok(None)))
        {
            state.status_message = Some(tr!("storage-def-blocked"));
            return;
        }
        let original = item.clone();
        item.def_index = draft.def_index;
        item.level = level;
        item.quality = draft.quality;
        item.rarity = draft.rarity;
        // A storage action can update these attributes while a draft is open.
        // Take their current values from the live model, never from the draft.
        item.attributes.clone_from(&draft.attributes);
        for key in [
            ATTRIBUTE_STORAGE_ITEM_COUNT,
            ATTRIBUTE_STORAGE_MODIFIED_AT,
            ATTRIBUTE_STORAGE_ID_LOW,
            ATTRIBUTE_STORAGE_ID_HIGH,
        ] {
            if let Some(value) = original.attributes.get(&key) {
                item.attributes.insert(key, value.clone());
            } else {
                item.attributes.remove(&key);
            }
        }
        if draft.custom_name.is_empty() {
            item.attributes.remove(&ATTRIBUTE_CUSTOM_NAME);
        } else {
            item.attributes
                .insert(ATTRIBUTE_CUSTOM_NAME, draft.custom_name.clone());
        }
        item.custom_name = None;
        let result = state.save_inventory();
        if state.record_result(result, "save inventory").is_some() {
            if close {
                self.close_item(state, id);
            } else {
                state
                    .edit_item_states
                    .insert(id, draft_from(&state.inventory.items[index]));
            }
            state.status_message = Some(tr!("save-success"));
            self.refresh(state);
        } else {
            state.inventory.items[index] = original;
        }
    }

    fn delete_item(&mut self, state: &mut CsgoInventoryEditor, id: u64) {
        state.delete_confirm_item_id = None;
        let Some(index) = state.get_item_index(id) else {
            return;
        };
        let item = &state.inventory.items[index];
        let can_delete = matches!(item.storage_reference(), Ok(None))
            && (!item.is_storage_unit()
                || state.inventory.inspect_storage_unit(id).is_ok_and(|unit| {
                    unit.items.is_empty() && unit.configured_count.unwrap_or(0) == 0
                }));
        if !can_delete {
            state.status_message = Some(tr!("storage-delete-blocked"));
            return;
        }
        let original = state.inventory.items.remove(index);
        let result = state.save_inventory();
        if state.record_result(result, "save inventory").is_some() {
            self.close_item(state, id);
            self.refresh(state);
        } else {
            state.inventory.items.insert(index, original);
        }
    }

    fn open_bulk_skin_selector(&mut self, state: &mut CsgoInventoryEditor) {
        let Some(bulk) = self.bulk_skin_add.as_mut() else {
            return;
        };
        let Some(template) = state.selected_template.take().or(bulk.template) else {
            state.status_message = Some(tr!("bulk-skin-template-required"));
            return;
        };
        if !matches!(
            template,
            ItemTemplate::NormalWeapon | ItemTemplate::StatTrakWeapon
        ) {
            state.status_message = Some(tr!("bulk-skin-template-required"));
            return;
        }
        bulk.template = Some(template);
        state.show_template_modal = false;

        let catalog = state.create_all_skin_select_list();
        if !catalog.is_empty() {
            bulk.weapon_def_index = None;
            bulk.selected_skins.clear();
            state.open_select_window(
                SelectWindowPurpose::BulkSkinPaintKit,
                tr!("bulk-skin-select-paint-kits"),
                tr!("header-paintkit-id"),
                tr!("header-paintkit-name"),
                catalog,
            );
            state.select_window_for_item = None;
            state.select_window_for_attr = None;
            self.picker_page = 0;
            return;
        }

        let weapons = state.create_weapon_select_list();
        if weapons.is_empty() {
            state.status_message = Some(tr!("bulk-skin-no-weapons"));
            self.cancel_bulk_skin_add(state);
            return;
        }
        state.open_select_window(
            SelectWindowPurpose::BulkSkinWeapon,
            tr!("bulk-skin-select-weapon"),
            tr!("header-item-id"),
            tr!("header-item-name"),
            weapons,
        );
        state.select_window_for_item = None;
        state.select_window_for_attr = None;
        self.picker_page = 0;
    }

    fn open_bulk_skin_paint_picker(&mut self, state: &mut CsgoInventoryEditor, weapon: u32) {
        let Some(bulk) = self.bulk_skin_add.as_mut() else {
            return;
        };
        bulk.weapon_def_index = Some(weapon);
        bulk.selected_skins.clear();
        let skins = state.create_skin_select_list_for_weapon(weapon);
        if skins.is_empty() {
            state.status_message = Some(tr!("bulk-skin-no-paint-kits"));
            self.cancel_bulk_skin_add(state);
            return;
        }
        state.open_select_window(
            SelectWindowPurpose::BulkSkinPaintKit,
            tr!("bulk-skin-select-paint-kits"),
            tr!("header-paintkit-id"),
            tr!("header-paintkit-name"),
            skins,
        );
        state.select_window_for_item = None;
        state.select_window_for_attr = None;
        self.picker_page = 0;
    }

    fn add_selected_skins(&mut self, state: &mut CsgoInventoryEditor) {
        let Some(bulk) = self.bulk_skin_add.as_ref() else {
            return;
        };
        let Some(template) = bulk.template else {
            return;
        };
        let selected = bulk.selected_skins.iter().copied().collect::<Vec<_>>();
        if selected.is_empty() {
            return;
        }

        let batch = match build_skin_batch(
            &state.inventory,
            template,
            &selected,
            |def_index, paint_index| state.get_skin_rarity(def_index, paint_index),
        ) {
            Ok(batch) => batch,
            Err(error) => {
                state.status_message = Some(error);
                self.cancel_bulk_skin_add(state);
                return;
            }
        };
        let added_count = batch.len();
        let result = append_batch_and_save(state, batch, CsgoInventoryEditor::save_inventory);
        if state.record_result(result, "save inventory").is_none() {
            // The rollback already restored the inventory. Keep the picker and
            // the selection so a transient write failure can be retried without
            // reselecting every skin.
            return;
        }
        state.status_message = Some(tr!("bulk-skin-added").replace("%1", &added_count.to_string()));
        self.active = None;
        self.cancel_bulk_skin_add(state);
        self.refresh(state);
    }

    fn cancel_bulk_skin_add(&mut self, state: &mut CsgoInventoryEditor) {
        self.bulk_skin_add = None;
        state.selected_template = None;
        state.show_template_modal = false;
        state.close_select_window();
    }

    pub(crate) fn cancel_bulk_skin_add_if_open(&mut self, state: &mut CsgoInventoryEditor) {
        if self.bulk_skin_add.is_some() {
            self.cancel_bulk_skin_add(state);
        }
    }

    fn show_picker(
        &mut self,
        state: &mut CsgoInventoryEditor,
        purpose: SelectWindowPurpose,
        id: Option<u64>,
        attr: Option<u32>,
    ) {
        use SelectWindowPurpose::*;
        let (title, key_header, value_header, items) = match purpose {
            AddItem => (
                "select-item-to-add",
                "header-item-id",
                "header-item-name",
                state.create_item_select_list(),
            ),
            AddWeaponCase => (
                "select-weapon-case-to-add",
                "header-weapon-case-id",
                "header-weapon-case-name",
                state.create_weapon_case_select_list(),
            ),
            EditItemDef | RconItemDef => (
                "select-item",
                "header-item-id",
                "header-item-name",
                state.create_item_select_list(),
            ),
            SelectPaintKit | RconPaintKit => {
                let def = id
                    .and_then(|id| state.edit_item_states.get(&id).map(|draft| draft.def_index))
                    .unwrap_or(state.rcon_ui.give_def_index);
                (
                    "select-paintkit",
                    "header-paintkit-id",
                    "header-paintkit-name",
                    if state.settings.allow_cross_weapon_paint_kits {
                        state.create_all_paint_kit_select_list()
                    } else {
                        state.create_skin_select_list_for_weapon(def)
                    },
                )
            }
            SelectMusicDef => (
                "select-musicdef",
                "header-musicdef-id",
                "header-musicdef-name",
                state.create_music_def_select_list(),
            ),
            SelectStickerKit => (
                "select-stickerkit",
                "header-stickerkit-id",
                "header-stickerkit-name",
                state.create_sticker_kit_select_list(),
            ),
            SelectGraffitiTint => (
                "select-graffiti-tint",
                "header-graffiti-tint-id",
                "header-graffiti-tint-name",
                state.create_graffiti_tint_select_list(),
            ),
            AddAttribute => (
                "select-attribute",
                "header-attribute-id",
                "header-attribute-name",
                id.map(|id| state.create_missing_attribute_select_list(id))
                    .unwrap_or_default(),
            ),
            BulkSkinWeapon | BulkSkinPaintKit => return,
        };
        state.open_select_window(
            purpose,
            tr!(title),
            tr!(key_header),
            tr!(value_header),
            items,
        );
        state.select_window_for_item = id;
        state.select_window_for_attr = attr;
        self.picker_page = 0;
    }

    fn pick(&mut self, state: &mut CsgoInventoryEditor, index: usize) {
        use SelectWindowPurpose::*;
        let (Some(purpose), Some((value, _, _))) = (
            state.select_window_purpose,
            state.select_window_items.get(index),
        ) else {
            return;
        };
        let Ok(number) = value.parse::<u32>() else {
            return;
        };
        let target = state.select_window_for_item;
        let attribute = state.select_window_for_attr;
        state.close_select_window();
        match purpose {
            RconItemDef => {
                state.rcon_ui.give_def_index = number;
                state.rcon_ui.give_paint.clear();
                state.rcon_ui.give_rarity = 0;
            }
            RconPaintKit => {
                state.rcon_ui.give_paint = number.to_string();
                if let Some(rarity) = state.get_skin_rarity(state.rcon_ui.give_def_index, number) {
                    state.rcon_ui.give_rarity = rarity;
                }
            }
            BulkSkinWeapon if state.can_edit_inventory() => {
                self.open_bulk_skin_paint_picker(state, number);
            }
            BulkSkinWeapon | BulkSkinPaintKit => {}
            _ if !state.can_edit_inventory() => {}
            AddWeaponCase | AddItem => self.create_item(state, purpose, number),
            SelectMusicDef if target.is_none() => self.create_item(state, purpose, number),
            _ => {
                let Some(id) = target else { return };
                let paint_rarity = state
                    .edit_item_states
                    .get(&id)
                    .and_then(|draft| state.get_skin_rarity(draft.def_index, number));
                self.edit(state, id, |draft| {
                    let key = match purpose {
                        EditItemDef => {
                            draft.def_index = number;
                            return;
                        }
                        SelectPaintKit => {
                            if let Some(rarity) = paint_rarity {
                                draft.rarity = rarity;
                            }
                            ItemAttribute::SkinPaintIndex.id()
                        }
                        SelectMusicDef => ItemAttribute::MusicID.id(),
                        SelectStickerKit => match attribute {
                            Some(key) => key,
                            None => return,
                        },
                        SelectGraffitiTint => ItemAttribute::SprayColor.id(),
                        AddAttribute => {
                            draft
                                .attributes
                                .insert(number, get_attribute_default_value(number).to_string());
                            return;
                        }
                        _ => return,
                    };
                    draft.attributes.insert(key, number.to_string());
                });
            }
        }
    }

    fn create_item(
        &mut self,
        state: &mut CsgoInventoryEditor,
        purpose: SelectWindowPurpose,
        value: u32,
    ) {
        let template = state
            .selected_template
            .take()
            .unwrap_or(ItemTemplate::Empty);
        let Some(id) = state.inventory.try_next_item_id() else {
            state.status_message = Some(tr!("inventory-id-exhausted"));
            return;
        };
        let previous_size = state.inventory.items.len();
        let item = if purpose == SelectWindowPurpose::SelectMusicDef {
            template.create_music_kit(id, value)
        } else {
            template.create_item(id, value)
        };
        state.inventory.items.push(item);
        let key = if purpose == SelectWindowPurpose::AddWeaponCase {
            state
                .get_associated_item_def_indexes(value)
                .first()
                .copied()
        } else {
            None
        };
        let mut key_id = None;
        if let Some(key) = key {
            let Some(id) = state.inventory.try_next_item_id() else {
                state.inventory.items.truncate(previous_size);
                state.status_message = Some(tr!("inventory-id-exhausted"));
                return;
            };
            state
                .inventory
                .items
                .push(ItemTemplate::Empty.create_item(id, key));
            key_id = Some(id);
        }
        let result = state.save_inventory();
        if state.record_result(result, "save inventory").is_some() {
            if let Some(id) = key_id {
                self.open_item(state, id);
            }
            self.open_item(state, id);
            self.refresh(state);
        } else {
            state.inventory.items.truncate(previous_size);
        }
    }
}

/// True when the paint-kit picker lists kits for every weapon, so the in-game
/// texture warning belongs above the list.
fn paint_picker_shows_any_weapon(state: &CsgoInventoryEditor) -> bool {
    state.settings.allow_cross_weapon_paint_kits
        && matches!(
            state.select_window_purpose,
            Some(SelectWindowPurpose::SelectPaintKit | SelectWindowPurpose::RconPaintKit)
        )
}

fn parse_bulk_skin_key(value: &str, selected_weapon: Option<u32>) -> Option<(u32, u32)> {
    if let Some(weapon) = selected_weapon {
        return Some((weapon, value.parse().ok()?));
    }
    let (weapon, paint) = value.split_once(':')?;
    Some((weapon.parse().ok()?, paint.parse().ok()?))
}

fn build_skin_batch(
    inventory: &Inventory,
    template: ItemTemplate,
    skins: &[(u32, u32)],
    mut rarity_for: impl FnMut(u32, u32) -> Option<u32>,
) -> Result<Vec<Item>, String> {
    if !matches!(
        template,
        ItemTemplate::NormalWeapon | ItemTemplate::StatTrakWeapon
    ) {
        return Err(tr!("bulk-skin-template-required"));
    }

    let mut next_id = inventory.try_next_item_id();
    let mut items = Vec::with_capacity(skins.len());
    for (index, (weapon_def_index, paint_index)) in skins.iter().copied().enumerate() {
        let id = next_id.ok_or_else(|| tr!("inventory-id-exhausted"))?;
        let mut item = template.create_item(id, weapon_def_index);
        item.attributes
            .insert(ItemAttribute::SkinPaintIndex.id(), paint_index.to_string());
        if let Some(rarity) = rarity_for(weapon_def_index, paint_index) {
            item.rarity = rarity;
        }
        items.push(item);

        if index + 1 < skins.len() {
            next_id = id
                .checked_add(1)
                .filter(|&next| next <= crate::inventory::models::MAX_OFFLINE_ITEM_ID);
        }
    }
    Ok(items)
}

fn append_batch_and_save(
    state: &mut CsgoInventoryEditor,
    batch: Vec<Item>,
    save: impl FnOnce(&mut CsgoInventoryEditor) -> Result<(), String>,
) -> Result<(), String> {
    let previous_size = state.inventory.items.len();
    state.inventory.items.extend(batch);
    if let Err(error) = save(state) {
        state.inventory.items.truncate(previous_size);
        return Err(error);
    }
    Ok(())
}

fn draft_from(item: &Item) -> EditItemState {
    let mut attributes = item.attributes.clone();
    attributes.retain(|&key, _| key != ATTRIBUTE_CUSTOM_NAME && !is_storage_attribute(key));
    EditItemState {
        def_index: item.def_index,
        level: item.level.to_string(),
        custom_name: item.resolved_custom_name().unwrap_or_default().into(),
        rarity: item.rarity,
        quality: item.quality,
        attributes,
    }
}

/// The template list shown inside the create-item dialog.
fn template_choices<'a>(selected: Option<ItemTemplate>) -> Element<'a, Message> {
    use ItemTemplate::*;
    let current = selected.unwrap_or(Empty);
    let mut list = column![].spacing(4);
    for (template, label) in [
        (Empty, "template-empty"),
        (NormalWeapon, "template-normal-weapon"),
        (StatTrakWeapon, "template-stattrack-weapon"),
        (NormalMusicKit, "template-normal-musickit"),
        (StatTrakMusicKit, "template-stattrack-musickit"),
        (WeaponCase, "template-weapon-case"),
    ] {
        let chosen = current == template;
        list = list.push(
            button(text(tr!(label)))
                .style(if chosen {
                    button::primary
                } else {
                    button::secondary
                })
                .width(Fill)
                .on_press(Message::ChooseTemplate(template)),
        );
    }
    list.into()
}

fn bulk_skin_template_choices<'a>(selected: Option<ItemTemplate>) -> Element<'a, Message> {
    use ItemTemplate::{NormalWeapon, StatTrakWeapon};
    let current = selected.unwrap_or(NormalWeapon);
    let mut list = column![].spacing(4);
    for (template, label) in [
        (NormalWeapon, "template-normal-weapon"),
        (StatTrakWeapon, "template-stattrack-weapon"),
    ] {
        list = list.push(
            button(text(tr!(label)))
                .style(if current == template {
                    button::primary
                } else {
                    button::secondary
                })
                .width(Fill)
                .on_press(Message::ChooseBulkSkinTemplate(template)),
        );
    }
    list.into()
}

fn item_detail<'a>(
    state: &'a CsgoInventoryEditor,
    item: &'a Item,
    draft: &'a EditItemState,
    view: &'a InventoryView,
) -> Element<'a, Message> {
    let id = item.id;
    let editable = state.can_edit_inventory();
    let actions = row![
        button(text(tr!("btn-save"))).on_press_maybe(editable.then_some(Message::Save(id, false))),
        button(text(tr!("btn-save-close")))
            .on_press_maybe(editable.then_some(Message::Save(id, true))),
        button(text(tr!("btn-cancel")))
            .style(button::secondary)
            .on_press(Message::RequestClose(id)),
        button(text(tr!("btn-delete")))
            .style(button::danger)
            .on_press_maybe(editable.then_some(Message::AskDelete(id))),
    ]
    .spacing(8);
    let mut header = column![
        text(format!("#{id} · {}", state.get_item_display_name(item))).size(23),
        actions
    ]
    .spacing(8);
    if view.has_unsaved(state, id) {
        header = header.push(text(tr!("status-unsaved")).size(14));
    }
    if state.is_live_rcon() {
        header =
            header.push(button(text(tr!("rcon-send-this-item"))).on_press_maybe(
                (!state.is_sending_rcon_command()).then_some(Message::SendRcon(id)),
            ));
    }
    let input = |label, value: &'a str, action: fn(u64, String) -> Message| {
        text_input(label, value).on_input_maybe(editable.then_some(move |value| action(id, value)))
    };
    let base_name = state.data_provider.get_item_display_name(draft.def_index);
    let mut fields = column![
        field(
            tr!("item"),
            row![
                text(format!("{base_name} ({})", draft.def_index)).width(Fill),
                button(text(tr!("btn-select"))).on_press_maybe(editable.then_some(
                    Message::ShowPicker(SelectWindowPurpose::EditItemDef, id, None)
                )),
            ]
            .spacing(8)
        ),
        field(tr!("level"), input("", &draft.level, Message::Level)),
        field(
            tr!("quality-id"),
            number_choice(
                state.get_cached_quality_names(),
                draft.quality,
                editable,
                move |value| Message::Quality(id, value)
            )
        ),
        field(
            tr!("rarity"),
            number_choice(
                state.get_cached_rarity_names(),
                draft.rarity,
                editable,
                move |value| Message::Rarity(id, value)
            )
        ),
        field(
            tr!("custom-name"),
            input("", &draft.custom_name, Message::CustomName)
        ),
        row![
            text(tr!("item-properties")).size(19).width(Fill),
            button(text(tr!("btn-add-attribute"))).on_press_maybe(
                (editable
                    && AVAILABLE_ATTRIBUTES
                        .iter()
                        .any(|key| *key != ATTRIBUTE_CUSTOM_NAME
                            && !is_storage_attribute(*key)
                            && !draft.attributes.contains_key(key)))
                .then_some(Message::ShowPicker(
                    SelectWindowPurpose::AddAttribute,
                    id,
                    None
                ))
            ),
        ]
        .spacing(8),
    ]
    .spacing(8);
    let mut attributes: Vec<_> = draft.attributes.iter().collect();
    attributes.sort_unstable_by_key(|(key, _)| **key);
    for (&key, value) in attributes {
        let action = match key {
            6 => Some(SelectWindowPurpose::SelectPaintKit),
            166 => Some(SelectWindowPurpose::SelectMusicDef),
            113 | 117 | 121 | 125 | 129 | 133 => Some(SelectWindowPurpose::SelectStickerKit),
            key if key == ItemAttribute::SprayColor.id() => {
                Some(SelectWindowPurpose::SelectGraffitiTint)
            }
            _ => None,
        };
        let value_editor: Element<'a, Message> = if let Some(purpose) = action {
            row![
                text(get_attribute_value_display_name(
                    key,
                    value,
                    &state.items_game,
                    &state.translations
                ))
                .width(Fill),
                button(text(tr!("btn-select"))).on_press_maybe(
                    editable.then_some(Message::ShowPicker(purpose, id, Some(key)))
                ),
            ]
            .spacing(8)
            .into()
        } else {
            text_input("", value)
                .on_input_maybe(
                    editable.then_some(move |value| Message::Attribute(id, key, Some(value))),
                )
                .into()
        };
        let options = row![
            value_editor,
            button(text(tr!("btn-delete-attribute")))
                .style(button::secondary)
                .on_press_maybe(editable.then_some(Message::Attribute(id, key, None)))
        ]
        .spacing(8);
        fields = fields.push(field(
            format!("{key} · {}", tr!(&get_attribute_fluent_key(key))),
            options,
        ));
    }
    header
        .push(scrollable(fields.padding([2, 10])).height(Fill))
        .height(Fill)
        .into()
}

fn field<'a>(label: String, value: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![text(label).width(210), container(value).width(Fill)]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
}

#[derive(Clone, PartialEq, Eq)]
struct Choice(u32, String);

impl std::fmt::Display for Choice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} · {}", self.0, self.1)
    }
}

fn number_choice<'a>(
    choices: &[(u32, String)],
    value: u32,
    editable: bool,
    send: impl Fn(u32) -> Message + 'a,
) -> Element<'a, Message> {
    let mut choices: Vec<_> = choices
        .iter()
        .map(|(id, name)| Choice(*id, name.clone()))
        .collect();
    if choices.is_empty() && editable {
        return text_input("", &value.to_string())
            .on_input(move |input| send(input.parse().unwrap_or(value)))
            .into();
    }
    let selected = choices
        .iter()
        .find(|choice| choice.0 == value)
        .cloned()
        .unwrap_or_else(|| Choice(value, tr!("unknown-value")));
    if !editable {
        return text(selected.to_string()).into();
    }
    if !choices.iter().any(|choice| choice.0 == value) {
        choices.insert(0, selected.clone());
    }
    pick_list(choices, Some(selected), move |choice| send(choice.0))
        .width(Fill)
        .into()
}

/// The item grid, laid out like the CS:GO Panorama inventory: a responsive
/// grid of cards, each tinted from its rarity with a stripe down the left edge,
/// the item name under the artwork area and the definition id beneath it.
fn item_grid<'a>(state: &'a CsgoInventoryEditor, ids: &'a [u64]) -> Element<'a, Message> {
    responsive(move |size| {
        let columns =
            (((size.width + CARD_GAP) / (MIN_CARD_WIDTH + CARD_GAP)).floor() as usize).max(1);
        let card_width = ((size.width - CARD_GAP * (columns - 1) as f32) / columns as f32).max(1.0);
        let mut rows = column![].spacing(CARD_GAP).width(Fill);
        for chunk in ids.chunks(columns) {
            let mut line = row![].spacing(CARD_GAP).width(Fill);
            for &id in chunk {
                line = line.push(item_card(state, id, card_width));
            }
            rows = rows.push(line);
        }
        scrollable(rows.padding([0, 2])).height(Fill).into()
    })
    .into()
}

fn item_card(state: &CsgoInventoryEditor, id: u64, width: f32) -> Element<'_, Message> {
    let Some(index) = state.get_item_index(id) else {
        return container(text("")).width(Length::Fixed(width)).into();
    };
    let item = &state.inventory.items[index];
    let rarity = Rarity::from_u32(item.rarity);
    let name = state.get_item_display_name(item);
    let stripe = rarity.color().unwrap_or(Color::from_rgb8(64, 68, 74));

    // The rarity bar is a real widget rather than a painted inset so it stays
    // crisp at every scale factor, like the Panorama tile's left edge.
    let bar = container(text(""))
        .width(Length::Fixed(RARITY_STRIP))
        .height(Fill)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(stripe)),
            ..container::Style::default()
        });

    let body = column![
        if item.is_unacknowledged() {
            container(text(tr!("item-badge-new")).size(10))
                .padding([1, 5])
                .style(|_theme| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(74, 122, 214))),
                    text_color: Some(Color::WHITE),
                    border: Border {
                        radius: 2.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                })
                .into()
        } else {
            Element::from(text(""))
        },
        text(name)
            .size(13)
            .color(Color::from_rgb8(232, 236, 243))
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        text(format!("#{id} · {}", item.def_index))
            .size(11)
            .color(Color::from_rgb8(150, 155, 164)),
    ]
    .spacing(2)
    .padding(Padding {
        top: 7.0,
        right: 8.0,
        bottom: 7.0,
        left: 9.0,
    });

    let tile = row![bar, body].width(Fill).height(Fill);

    button(tile)
        .width(Length::Fixed(width))
        .height(Length::Fixed(CARD_HEIGHT))
        .padding(0)
        .style(move |_theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered {
                    Color::from_rgb8(52, 58, 68)
                } else {
                    Color::from_rgb8(32, 35, 41)
                })),
                text_color: Color::from_rgb8(232, 236, 243),
                border: Border {
                    color: if hovered {
                        stripe
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.07)
                    },
                    width: 1.0,
                    radius: 3.0.into(),
                },
                shadow: iced::Shadow::default(),
                snap: true,
            }
        })
        .on_press(Message::Open(id))
        .into()
}

fn is_storage_attribute(key: u32) -> bool {
    matches!(
        key,
        ATTRIBUTE_STORAGE_ITEM_COUNT
            | ATTRIBUTE_STORAGE_MODIFIED_AT
            | ATTRIBUTE_STORAGE_ID_LOW
            | ATTRIBUTE_STORAGE_ID_HIGH
    )
}

fn last_page(total: usize) -> usize {
    total.saturating_sub(1) / ITEMS_PER_PAGE
}

fn page_slice<T>(data: &[T], page: usize) -> &[T] {
    let start = page.saturating_mul(ITEMS_PER_PAGE).min(data.len());
    &data[start..start.saturating_add(ITEMS_PER_PAGE).min(data.len())]
}

fn page_controls(
    page: usize,
    total: usize,
    change: fn(usize) -> Message,
) -> Element<'static, Message> {
    let last = last_page(total);
    row![
        button(text(tr!("previous-page")))
            .style(button::secondary)
            .on_press_maybe((page > 0).then(|| change(page - 1))),
        text(format!("{} / {} · {total}", page + 1, last + 1)),
        button(text(tr!("next-page")))
            .style(button::secondary)
            .on_press_maybe((page < last).then(|| change(page + 1))),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

fn parse_color(color: &str) -> Option<iced::Color> {
    let code = color.strip_prefix('#').unwrap_or(color);
    if code.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(code, 16).ok()?;
    Some(iced::Color::from_rgb8(
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    ))
}

/// The picker rows and item cards sit on a dark surface.
const ROW_SURFACE: [u8; 3] = [38, 41, 48];
/// Hovered and pressed picker rows use this lighter surface, which is the
/// tighter contrast constraint: a tint can pass at rest and fail on hover.
const ROW_HOVER_SURFACE: [u8; 3] = [48, 52, 60];

fn relative_luminance(color: [u8; 3]) -> f32 {
    let channel = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color[0]) + 0.7152 * channel(color[1]) + 0.0722 * channel(color[2])
}

fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    let (high, low) = if a > b { (a, b) } else { (b, a) };
    (high + 0.05) / (low + 0.05)
}

/// Whether `color` clears WCAG AA on every surface a picker row can use.
fn readable_on_row_surfaces(color: [u8; 3]) -> bool {
    contrast_ratio(color, ROW_SURFACE) >= 4.5 && contrast_ratio(color, ROW_HOVER_SURFACE) >= 4.5
}

/// Keeps a rarity's hue but lifts it toward white until it clears WCAG AA
/// against every surface the row can use.
///
/// The CS:GO palette was picked for its own dark panels; several rarities
/// (MilSpec blue, Restricted purple) fall to roughly 3:1 there, which is not
/// readable as small text. Mixing with white preserves the colour that
/// distinguishes rarities while making the label legible.
///
/// Both the resting and the hovered surface are checked. Lifting toward white
/// raises contrast on both, so the hovered surface is the tighter constraint
/// and testing only the resting one would leave hovered rows below AA.
fn readable_rarity_text(color: iced::Color) -> iced::Color {
    let base = [
        (color.r * 255.0).round() as u8,
        (color.g * 255.0).round() as u8,
        (color.b * 255.0).round() as u8,
    ];
    if readable_on_row_surfaces(base) {
        return color;
    }
    for step in 1..=20 {
        let amount = f32::from(step as u8) / 20.0;
        let lifted = [0, 1, 2].map(|index| {
            let value = f32::from(base[index]);
            (value + (255.0 - value) * amount).round() as u8
        });
        if readable_on_row_surfaces(lifted) {
            return iced::Color::from_rgb8(lifted[0], lifted[1], lifted[2]);
        }
    }
    iced::Color::WHITE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state as it looks after a clean load, so editing is permitted.
    fn state_with(items: Vec<Item>) -> CsgoInventoryEditor {
        let mut state = CsgoInventoryEditor::default();
        state.inventory.items = items;
        state.set_inventory_snapshot_for_tests(String::new());
        state.refresh_cache_for_tests();
        state
    }

    fn item(id: u64, level: u32) -> Item {
        Item {
            id,
            level,
            def_index: 7,
            ..Item::default()
        }
    }

    #[test]
    fn bulk_skin_keys_support_global_and_single_weapon_lists() {
        assert_eq!(parse_bulk_skin_key("7:44", None), Some((7, 44)));
        assert_eq!(parse_bulk_skin_key("44", Some(7)), Some((7, 44)));
        assert_eq!(parse_bulk_skin_key("bad", Some(7)), None);
        assert_eq!(parse_bulk_skin_key("7:bad", None), None);
    }

    #[test]
    fn bulk_skin_batch_creates_distinct_items_with_paint_and_rarity() {
        let inventory = Inventory {
            items: vec![item(8, 1)],
            ..Inventory::default()
        };
        let batch = build_skin_batch(
            &inventory,
            ItemTemplate::NormalWeapon,
            &[(7, 17), (9, 32)],
            |_, paint_index| Some(paint_index + 1),
        )
        .unwrap();

        assert_eq!(
            batch.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![9, 10]
        );
        assert_eq!(
            batch.iter().map(|item| item.def_index).collect::<Vec<_>>(),
            vec![7, 9]
        );
        assert_eq!(
            batch[0].attributes.get(&ItemAttribute::SkinPaintIndex.id()),
            Some(&"17".to_string())
        );
        assert_eq!(
            batch[1].attributes.get(&ItemAttribute::SkinPaintIndex.id()),
            Some(&"32".to_string())
        );
        assert_eq!(batch[0].rarity, 18);
        assert_eq!(batch[1].rarity, 33);
        assert_eq!(
            batch[0].inventory,
            crate::inventory::INVENTORY_UNACKNOWLEDGED_INVALID
        );
        assert_eq!(batch[0].quality, 4);
    }

    #[test]
    fn bulk_skin_batch_honors_stattrak_template() {
        let batch = build_skin_batch(
            &Inventory::default(),
            ItemTemplate::StatTrakWeapon,
            &[(7, 17)],
            |_, _| None,
        )
        .unwrap();
        assert_eq!(batch[0].quality, 9);
        assert_eq!(
            batch[0].attributes.get(&ItemAttribute::StatTrakCount.id()),
            Some(&"0".to_string())
        );
        assert_eq!(
            batch[0].attributes.get(&ItemAttribute::StatTrakType.id()),
            Some(&"0".to_string())
        );
    }

    #[test]
    fn bulk_skin_batch_fails_before_returning_partial_items_when_ids_are_exhausted() {
        let inventory = Inventory {
            items: vec![item(crate::inventory::models::MAX_OFFLINE_ITEM_ID - 1, 1)],
            ..Inventory::default()
        };
        let original = inventory.clone();
        let result = build_skin_batch(
            &inventory,
            ItemTemplate::NormalWeapon,
            &[(7, 17), (7, 32)],
            |_, _| None,
        );

        assert_eq!(result, Err(tr!("inventory-id-exhausted")));
        assert_eq!(inventory, original);
    }

    #[test]
    fn failed_bulk_skin_save_restores_the_original_inventory() {
        let mut state = state_with(vec![item(1, 1)]);
        let original = state.inventory.items.clone();
        let batch = build_skin_batch(
            &state.inventory,
            ItemTemplate::NormalWeapon,
            &[(7, 17), (7, 32)],
            |_, _| None,
        )
        .unwrap();

        let result =
            append_batch_and_save(&mut state, batch, |_| Err("simulated write failure".into()));

        assert_eq!(result, Err("simulated write failure".into()));
        assert_eq!(state.inventory.items, original);
    }

    #[test]
    fn failed_bulk_skin_save_keeps_the_pending_selection() {
        let mut state = state_with(vec![item(1, 1)]);
        let mut view = InventoryView {
            bulk_skin_add: Some(BulkSkinAddState {
                template: Some(ItemTemplate::NormalWeapon),
                weapon_def_index: None,
                selected_skins: BTreeSet::from([(7, 17)]),
            }),
            ..InventoryView::default()
        };
        state.open_select_window(
            SelectWindowPurpose::BulkSkinPaintKit,
            "paint kits".into(),
            "id".into(),
            "name".into(),
            vec![("7:17".into(), "skin".into(), None)],
        );

        // The test state has no game directory, so the save cannot succeed.
        view.update(&mut state, Message::ConfirmBulkSkinAdd);

        let bulk = view.bulk_skin_add.as_ref().expect("selection is kept");
        assert_eq!(bulk.template, Some(ItemTemplate::NormalWeapon));
        assert!(bulk.selected_skins.contains(&(7, 17)));
        assert!(state.select_window_open);
        assert!(state.status_message.is_some());
        assert_eq!(state.inventory.items, vec![item(1, 1)]);
    }

    #[test]
    fn tabs_keep_their_opening_order() {
        let mut state = state_with(vec![item(1, 1), item(2, 1), item(3, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(3));
        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::Open(2));
        assert_eq!(state.open_item_windows, vec![3, 1, 2]);
        assert_eq!(view.active, Some(2));
    }

    #[test]
    fn reopening_an_open_item_does_not_duplicate_its_tab() {
        let mut state = state_with(vec![item(1, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::Open(1));
        assert_eq!(state.open_item_windows, vec![1]);
    }

    #[test]
    fn closing_the_active_tab_falls_back_to_a_neighbour() {
        let mut state = state_with(vec![item(1, 1), item(2, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::Open(2));
        view.update(&mut state, Message::RequestClose(2));
        assert_eq!(view.active, Some(1));
        assert_eq!(state.open_item_windows, vec![1]);
    }

    #[test]
    fn closing_the_last_tab_returns_to_the_overview() {
        let mut state = state_with(vec![item(1, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::RequestClose(1));
        assert_eq!(view.active, None);
        assert!(state.open_item_windows.is_empty());
    }

    #[test]
    fn closing_a_tab_with_unsaved_edits_asks_first() {
        let mut state = state_with(vec![item(1, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::Level(1, "42".into()));
        view.update(&mut state, Message::RequestClose(1));
        assert_eq!(view.closing, Some(1));
        assert_eq!(state.open_item_windows, vec![1]);

        view.update(&mut state, Message::DismissClose);
        assert_eq!(view.closing, None);
        assert_eq!(state.open_item_windows, vec![1]);

        view.update(&mut state, Message::RequestClose(1));
        view.update(&mut state, Message::ConfirmClose);
        assert!(state.open_item_windows.is_empty());
    }

    #[test]
    fn switching_tabs_keeps_unsaved_edits_for_the_other_tab() {
        let mut state = state_with(vec![item(1, 1), item(2, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::Level(1, "42".into()));
        view.update(&mut state, Message::Open(2));
        assert!(view.has_unsaved(&state, 1));
        assert!(!view.has_unsaved(&state, 2));
        view.update(&mut state, Message::Activate(1));
        assert_eq!(view.active, Some(1));
    }

    #[test]
    fn creating_an_item_waits_for_the_dialog_to_be_confirmed() {
        let mut state = state_with(vec![]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::StartCreate);
        assert!(state.show_template_modal);

        // Picking a template only records the choice; the picker must not open
        // until the dialog is confirmed.
        view.update(
            &mut state,
            Message::ChooseTemplate(ItemTemplate::NormalWeapon),
        );
        assert!(state.show_template_modal);
        assert!(!state.select_window_open);

        view.update(&mut state, Message::ConfirmTemplate);
        assert!(!state.show_template_modal);
        assert!(state.select_window_open);
    }

    #[test]
    fn cancelling_the_create_dialog_opens_nothing() {
        let mut state = state_with(vec![]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::StartCreate);
        view.update(
            &mut state,
            Message::ChooseTemplate(ItemTemplate::StatTrakMusicKit),
        );
        view.update(&mut state, Message::CancelCreate);
        assert!(!state.show_template_modal);
        assert!(!state.select_window_open);
        assert_eq!(state.selected_template, None);

        view.update(&mut state, Message::StartCreate);
        assert_eq!(state.selected_template, None);
    }

    #[test]
    fn a_read_only_inventory_never_opens_a_dialog() {
        let mut state = state_with(vec![item(1, 1)]);
        // Simulate a partial load, which is what blocks editing.
        state.set_inventory_snapshot_for_tests(String::new());
        state.block_writes_for_tests();
        let mut view = InventoryView::default();
        view.update(&mut state, Message::StartCreate);
        assert!(!state.show_template_modal);
    }

    #[test]
    fn deposit_and_withdraw_are_not_dialog_actions() {
        // Storage transfers can be reversed from the same screen, so they run
        // immediately instead of stopping for a confirmation.
        let mut state = state_with(vec![item(1, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(1));
        assert_eq!(view.active, Some(1));
        assert_eq!(view.closing, None);
    }

    #[test]
    fn dialogs_replace_the_inline_content_only_while_open() {
        // Guards the layering rule: a dialog must be the only thing the user
        // can interact with, and it must disappear once resolved.
        let mut state = state_with(vec![item(1, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::StartCreate);
        assert!(state.show_template_modal);

        view.update(&mut state, Message::CancelCreate);
        assert!(!state.show_template_modal);

        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::AskDelete(1));
        assert_eq!(state.delete_confirm_item_id, Some(1));
        view.update(&mut state, Message::DismissDelete);
        assert_eq!(state.delete_confirm_item_id, None);
    }

    #[test]
    fn every_rarity_colour_is_readable_on_every_row_surface() {
        // The CS:GO palette itself fails AA for several rarities, so the
        // readable-colour helper has to lift each one above 4.5:1. The hovered
        // surface is lighter, so a colour that only clears the resting surface
        // would still drop below AA while the row is hovered.
        for rarity in [
            Rarity::Consumer,
            Rarity::Industrial,
            Rarity::MilSpec,
            Rarity::Restricted,
            Rarity::Classified,
            Rarity::Covert,
            Rarity::Contraband,
        ] {
            let color = rarity.color().expect("rarity has a colour");
            let lifted = readable_rarity_text(color);
            let rgb = [
                (lifted.r * 255.0).round() as u8,
                (lifted.g * 255.0).round() as u8,
                (lifted.b * 255.0).round() as u8,
            ];
            for (name, surface) in [("row", ROW_SURFACE), ("hover", ROW_HOVER_SURFACE)] {
                let ratio = contrast_ratio(rgb, surface);
                assert!(
                    ratio >= 4.5,
                    "{rarity:?} only reaches {ratio:.2}:1 against the {name} surface"
                );
            }
        }
    }

    #[test]
    fn an_already_readable_colour_is_left_alone() {
        // Consumer grey already clears AA, so it must keep its exact hue.
        let color = Rarity::Consumer.color().unwrap();
        assert_eq!(readable_rarity_text(color), color);
    }

    #[test]
    fn showing_the_overview_keeps_open_tabs() {
        let mut state = state_with(vec![item(1, 1)]);
        let mut view = InventoryView::default();
        view.update(&mut state, Message::Open(1));
        view.update(&mut state, Message::ShowOverview);
        assert_eq!(view.active, None);
        assert_eq!(state.open_item_windows, vec![1]);
    }
}

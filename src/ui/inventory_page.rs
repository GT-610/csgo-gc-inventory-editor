use crate::app::{CsgoInventoryEditor, EditItemState, ItemTemplate, Rarity, SelectWindowPurpose};
use crate::inventory::storage::{
    ATTRIBUTE_STORAGE_ID_HIGH, ATTRIBUTE_STORAGE_ID_LOW, ATTRIBUTE_STORAGE_ITEM_COUNT,
    ATTRIBUTE_STORAGE_MODIFIED_AT, STORAGE_UNIT_DEF_INDEX,
};
use crate::inventory::{
    ATTRIBUTE_CUSTOM_NAME, AVAILABLE_ATTRIBUTES, Item, ItemAttribute, get_attribute_default_value,
    get_attribute_fluent_key, get_attribute_value_display_name,
};
use crate::tr;
use iced::widget::{button, column, container, pick_list, row, scrollable, text, text_input};
use iced::{Element, Fill};

const ROWS_PER_PAGE: usize = 60;

type Message = InventoryMessage;

#[derive(Debug, Clone)]
pub(crate) enum InventoryMessage {
    Search(String),
    SearchPicker(String),
    ListPage(usize),
    PickerPage(usize),
    Open(u64),
    Close(u64),
    StartCreate,
    ChooseTemplate(ItemTemplate),
    CancelCreate,
    ShowPicker(SelectWindowPurpose, u64, Option<u32>),
    DismissPicker,
    Pick(usize),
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
pub(crate) struct InventoryView {
    active: Option<u64>,
    query: String,
    filtered: Vec<u64>,
    page: usize,
    picker_page: usize,
    diagnostics: bool,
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
            Message::Close(id) => self.close_item(state, id),
            Message::StartCreate if state.can_edit_inventory() => {
                self.active = None;
                state.show_template_modal = true;
            }
            Message::CancelCreate => {
                self.active = None;
                state.show_template_modal = false;
            }
            Message::ChooseTemplate(template) if state.can_edit_inventory() => {
                state.selected_template = Some(template);
                state.show_template_modal = false;
                let purpose = if template.is_music_kit() {
                    SelectWindowPurpose::SelectMusicDef
                } else if template.is_weapon_case() {
                    SelectWindowPurpose::AddWeaponCase
                } else {
                    SelectWindowPurpose::AddItem
                };
                self.show_picker(state, purpose, None, None);
            }
            Message::ShowPicker(purpose, id, attribute) if state.can_edit_inventory() => {
                self.show_picker(state, purpose, Some(id), attribute);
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
        if let Some(id) = state.delete_confirm_item_id
            && state.can_edit_inventory()
            && let Some(index) = state.get_item_index(id)
        {
            let name = state.get_item_display_name(&state.inventory.items[index]);
            page = page
                .push(text(tr!("modal-delete-message").replace("%1", &name)))
                .push(
                    row![
                        button(text(tr!("btn-cancel"))).on_press(Message::DismissDelete),
                        button(text(tr!("btn-delete")))
                            .style(button::danger)
                            .on_press(Message::Delete(id)),
                    ]
                    .spacing(8),
                );
        }
        if state.show_template_modal && state.can_edit_inventory() {
            return page.push(template_picker()).into();
        }
        let mut open: Vec<_> = state.open_item_windows.iter().copied().collect();
        open.sort_unstable();
        if !open.is_empty() {
            let mut tabs =
                row![button(text(tr!("sidebar-inventory"))).on_press(Message::CancelCreate)]
                    .spacing(4);
            for id in open {
                tabs = tabs.push(button(text(format!("#{id}"))).on_press(Message::Open(id)));
            }
            page = page.push(
                scrollable(tabs).direction(scrollable::Direction::Horizontal(Default::default())),
            );
        }
        if let Some(id) = self.active
            && let Some(draft) = state.edit_item_states.get(&id)
            && let Some(index) = state.get_item_index(id)
        {
            return page
                .push(item_detail(state, &state.inventory.items[index], draft))
                .into();
        }
        let add = button(text(tr!("btn-add-item")))
            .on_press_maybe(state.can_edit_inventory().then_some(Message::StartCreate));
        let search = text_input(&tr!("search"), &self.query).on_input(Message::Search);
        let header = row![search, add].spacing(8);
        let visible = page_slice(&self.filtered, self.page);
        let entries = visible.iter().filter_map(|&id| {
            let item = &state.inventory.items[state.get_item_index(id)?];
            let name = state.get_item_display_name(item);
            let label = row![
                text(format!("#{id}")).width(95),
                match Rarity::from_u32(item.rarity).color() {
                    Some(color) => text(name).color(color),
                    None => text(name),
                }
                .width(Fill),
                text(format!("{} {}", tr!("header-item-id"), item.def_index)).size(13),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center);
            Some(
                button(label)
                    .style(button::secondary)
                    .width(Fill)
                    .on_press(Message::Open(id))
                    .into(),
            )
        });
        if visible.is_empty() {
            return page
                .push(header)
                .push(text(tr!("no-search-results")))
                .into();
        }
        page.push(header)
            .push(page_controls(
                self.page,
                self.filtered.len(),
                Message::ListPage,
            ))
            .push(scrollable(column(entries).spacing(3).padding([0, 10])).height(Fill))
            .into()
    }

    pub(crate) fn picker<'a>(&self, state: &'a CsgoInventoryEditor) -> Element<'a, Message> {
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
                let name = match color.as_deref().and_then(parse_color) {
                    Some(color) => text(name).color(color),
                    None => text(name),
                };
                button(row![text(id).width(105), name].spacing(12))
                    .style(button::secondary)
                    .on_press(Message::Pick(index))
                    .width(Fill)
                    .into()
            });
        column![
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
            scrollable(column(entries).spacing(3).padding([0, 10])).height(Fill),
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
            state.open_item_windows.insert(id);
            state.show_template_modal = false;
            self.active = Some(id);
        }
    }

    fn close_item(&mut self, state: &mut CsgoInventoryEditor, id: u64) {
        state.open_item_windows.remove(&id);
        state.edit_item_states.remove(&id);
        if self.active == Some(id) {
            self.active = None;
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
                    state.create_skin_select_list_for_weapon(def),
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

fn template_picker() -> Element<'static, Message> {
    use ItemTemplate::*;
    let mut list = column![text(tr!("select-template")).size(22)].spacing(10);
    for (template, label) in [
        (Empty, "template-empty"),
        (NormalWeapon, "template-normal-weapon"),
        (StatTrakWeapon, "template-stattrack-weapon"),
        (NormalMusicKit, "template-normal-musickit"),
        (StatTrakMusicKit, "template-stattrack-musickit"),
        (WeaponCase, "template-weapon-case"),
    ] {
        list = list.push(button(text(tr!(label))).on_press(Message::ChooseTemplate(template)));
    }
    list.push(
        button(text(tr!("btn-cancel")))
            .style(button::secondary)
            .on_press(Message::CancelCreate),
    )
    .into()
}

fn item_detail<'a>(
    state: &'a CsgoInventoryEditor,
    item: &'a Item,
    draft: &'a EditItemState,
) -> Element<'a, Message> {
    let id = item.id;
    let editable = state.can_edit_inventory();
    let actions = row![
        button(text(tr!("btn-save"))).on_press_maybe(editable.then_some(Message::Save(id, false))),
        button(text(tr!("btn-save-close")))
            .on_press_maybe(editable.then_some(Message::Save(id, true))),
        button(text(tr!("btn-cancel")))
            .style(button::secondary)
            .on_press(Message::Close(id)),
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
    let modified = draft.def_index != item.def_index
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
            .any(|(key, value)| item.attributes.get(key) != Some(value));
    if modified {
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
    total.saturating_sub(1) / ROWS_PER_PAGE
}

fn page_slice<T>(data: &[T], page: usize) -> &[T] {
    let start = page.saturating_mul(ROWS_PER_PAGE).min(data.len());
    &data[start..start.saturating_add(ROWS_PER_PAGE).min(data.len())]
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

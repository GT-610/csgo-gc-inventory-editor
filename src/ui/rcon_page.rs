use crate::app::{CsgoInventoryEditor, SelectWindowPurpose};
use crate::inventory::ItemAttribute;
use crate::rcon::commands::{build_give_item_command, is_valid_quality, is_valid_rarity};
use crate::rcon::inventory::{InventoryCommand, InventoryResponse};
use crate::tr;
use iced::widget::{button, column, pick_list, row, rule, scrollable, text, text_input};
use iced::{Element, Fill};

#[derive(Debug, Clone)]
pub enum RconMessage {
    Input(Field, String),
    Connect,
    Disconnect,
    Raw,
    Quick(&'static str),
    Give,
    Remove,
    Select(SelectWindowPurpose),
    Inventory(InventoryOperation),
    ToggleLog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Address,
    Port,
    Password,
    Raw,
    DefIndex,
    Count,
    Level,
    Quality,
    Rarity,
    Name,
    Paint,
    Seed,
    Wear,
    StatTrak,
    RemoveId,
    Limit,
    Query,
    InfoId,
}

#[derive(Debug, Clone, Copy)]
pub enum InventoryOperation {
    List,
    Find,
    Info,
    InfoFor(u64),
    Save,
}

#[derive(Default)]
pub struct RconForm {
    values: std::collections::BTreeMap<Field, String>,
    log: bool,
}

impl RconForm {
    fn value<'a>(&'a self, field: Field, fallback: &'a str) -> &'a str {
        self.values
            .get(&field)
            .map(String::as_str)
            .unwrap_or(fallback)
    }

    pub fn picker_applied(&mut self, purpose: SelectWindowPurpose) {
        match purpose {
            SelectWindowPurpose::RconItemDef => {
                for field in [Field::DefIndex, Field::Paint, Field::Rarity] {
                    self.values.remove(&field);
                }
            }
            SelectWindowPurpose::RconPaintKit => {
                self.values.remove(&Field::Paint);
                self.values.remove(&Field::Rarity);
            }
            _ => {}
        }
    }

    fn number<T: std::str::FromStr>(
        &self,
        field: Field,
        fallback: &str,
        key: &str,
    ) -> Result<T, String> {
        self.value(field, fallback)
            .trim()
            .parse()
            .map_err(|_| format!("{} {}", tr!("invalid-value"), tr!(key)))
    }
}

pub fn view<'a>(state: &'a CsgoInventoryEditor, form: &'a RconForm) -> Element<'a, RconMessage> {
    use Field::*;
    let ui = &state.rcon_ui;
    let connected = state.is_live_rcon();
    let connecting = state.is_connecting_rcon();
    let busy = state.is_sending_rcon_command();
    let editable = !connected && !connecting;
    let send = connected && !busy;
    let port = ui.port.to_string();
    let input = |key: &str, field, value: &str, active: bool| {
        let mut input = text_input(&tr!(key), form.value(field, value))
            .on_input_maybe(active.then_some(move |value| RconMessage::Input(field, value)));
        if matches!(field, Password) {
            input = input.secure(true);
        }
        input
    };
    let action = |key: &str, message, active: bool| {
        button(text(tr!(key))).on_press_maybe(active.then_some(message))
    };
    let connection = row![
        input("rcon-address", Address, &ui.address, editable),
        input("rcon-port", Port, &port, editable).width(86),
        input("rcon-password", Password, &ui.password, editable),
        action("rcon-connect", RconMessage::Connect, editable),
        // Keep Disconnect available while connected or connecting, but not while
        // a command is in flight: dropping the result receiver then would hide
        // the outcome of a save the GC may already have committed.
        action(
            "rcon-disconnect",
            RconMessage::Disconnect,
            (connected || connecting) && !busy
        ),
    ]
    .spacing(8);
    let mut content = column![
        text(tr!(if connecting {
            "rcon-connecting"
        } else if connected {
            "rcon-status-connected"
        } else {
            "rcon-status-disconnected"
        })),
        connection,
        rule::horizontal(1),
        text(tr!("rcon-inventory-title")).size(19),
        row![
            input("rcon-list-limit", Limit, "", send).width(125),
            action(
                "rcon-list-items",
                RconMessage::Inventory(InventoryOperation::List),
                send
            ),
            input("rcon-find-placeholder", Query, "", send),
            action(
                "rcon-find-item",
                RconMessage::Inventory(InventoryOperation::Find),
                send
            ),
        ]
        .spacing(8),
        row![
            input("rcon-full-item-id", InfoId, "", send),
            action(
                "rcon-item-info",
                RconMessage::Inventory(InventoryOperation::Info),
                send
            ),
            action(
                "rcon-save-inventory",
                RconMessage::Inventory(InventoryOperation::Save),
                send
            ),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .padding([2, 10]);
    if let Some(result) = &ui.inventory_response {
        let mut summary = column![].spacing(4);
        match result {
            InventoryResponse::Items(items) => {
                summary = summary.push(text(format!(
                    "{} / {}{}",
                    items.items.len(),
                    items.total,
                    if items.truncated { " …" } else { "" }
                )));
                for item in &items.items {
                    summary = summary.push(
                        row![
                            text(format!("{} · {} · {}", item.id, item.def_index, item.name))
                                .width(Fill),
                            action(
                                "rcon-item-info",
                                RconMessage::Inventory(InventoryOperation::InfoFor(item.id)),
                                send
                            ),
                        ]
                        .spacing(8),
                    );
                }
            }
            InventoryResponse::Item(details) => {
                summary = summary.push(text(format!(
                    "{} · {} · {}",
                    details.item.id, details.item.def_index, details.item.name
                )));
                for (id, value) in &details.attributes {
                    summary = summary.push(text(format!("{id} · {value}")).size(14));
                }
            }
            InventoryResponse::Saved => summary = summary.push(text(tr!("rcon-inventory-saved"))),
        }
        content = content.push(scrollable(summary).height(145));
    }
    content = content.push(rule::horizontal(1));
    // Resolve the name from the definition Give would actually send, not from
    // the last committed one: the user may have typed a different id.
    let name = form
        .value(DefIndex, &ui.give_def_index.to_string())
        .trim()
        .parse::<u32>()
        .map(|def_index| state.data_provider.get_item_display_name(def_index))
        .unwrap_or_default();

    let raw = input("rcon-raw-command", Raw, &ui.command_input, send)
        .on_submit_maybe(send.then_some(RconMessage::Raw));
    let report = if busy {
        tr!("rcon-sending")
    } else {
        ui.last_response.clone()
    };
    content = content.extend([
        text(tr!("rcon-give-item")).size(19).into(),
        row![
            input(
                "rcon-defindex",
                DefIndex,
                &ui.give_def_index.to_string(),
                send
            )
            .width(100),
            text(name).width(Fill),
            action(
                "btn-select",
                RconMessage::Select(SelectWindowPurpose::RconItemDef),
                send
            )
        ]
        .spacing(8)
        .into(),
        row![
            label_input(
                "rcon-count",
                input("rcon-count", Count, &ui.give_count.to_string(), send)
            ),
            label_input(
                "level",
                input("level", Level, &ui.give_level.to_string(), send)
            ),
            label_input(
                "quality-id",
                named_choice(
                    form,
                    Quality,
                    ui.give_quality,
                    state.get_cached_quality_names(),
                    is_valid_quality,
                    send
                )
            ),
            label_input(
                "rarity",
                named_choice(
                    form,
                    Rarity,
                    ui.give_rarity,
                    state.get_cached_rarity_names(),
                    is_valid_rarity,
                    send
                )
            ),
        ]
        .spacing(8)
        .into(),
        row![
            input("custom-name", Name, &ui.give_custom_name, send),
            input("rcon-paint", Paint, &ui.give_paint, send).width(95),
            action(
                "select-paintkit",
                RconMessage::Select(SelectWindowPurpose::RconPaintKit),
                send
            ),
        ]
        .spacing(8)
        .into(),
        row![
            input("rcon-seed", Seed, &ui.give_seed, send),
            input("rcon-wear", Wear, &ui.give_wear, send),
            input("rcon-stattrak", StatTrak, &ui.give_stattrak, send),
            action("rcon-give", RconMessage::Give, send),
        ]
        .spacing(8)
        .into(),
        row![
            input("rcon-full-item-id", RemoveId, &ui.remove_item_id, send),
            action("rcon-remove-item", RconMessage::Remove, send)
        ]
        .spacing(8)
        .into(),
        rule::horizontal(1).into(),
        row![raw, action("rcon-send", RconMessage::Raw, send)]
            .spacing(8)
            .into(),
        row([
            ("rcon-ping", "ping"),
            ("rcon-status", "status"),
            ("rcon-help", "help"),
            ("rcon-clients", "clients"),
            ("rcon-refresh-inventory", "refresh_inventory"),
        ]
        .into_iter()
        .map(|(label, command)| action(label, RconMessage::Quick(command), send).into()))
        .spacing(8)
        .into(),
        text(tr!("rcon-last-response")).size(19).into(),
        text(report).size(14).into(),
        action("rcon-log", RconMessage::ToggleLog, true).into(),
    ]);
    if form.log {
        for entry in &ui.log {
            content = content.push(text(entry).size(14));
        }
    }
    scrollable(content).height(Fill).into()
}

#[derive(Clone, PartialEq)]
struct NumericChoice(u32, String);

impl std::fmt::Display for NumericChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} · {}", self.0, self.1)
    }
}

fn named_choice<'a>(
    form: &RconForm,
    field: Field,
    fallback: u32,
    names: &[(u32, String)],
    valid: fn(u32) -> bool,
    active: bool,
) -> Element<'a, RconMessage> {
    let fallback = fallback.to_string();
    let value = form.value(field, &fallback);
    if names.is_empty() {
        return text_input("", value)
            .on_input_maybe(active.then_some(move |value| RconMessage::Input(field, value)))
            .into();
    }
    let mut choices: Vec<_> = (0..=99)
        .filter(|&value| valid(value))
        .map(|value| {
            let label = names
                .iter()
                .find(|(id, _)| *id == value)
                .map(|(_, label)| label.clone())
                .unwrap_or_else(|| tr!("unknown-value"));
            NumericChoice(value, label)
        })
        .collect();
    let selected = value.parse::<u32>().ok().map(|number| {
        choices
            .iter()
            .find(|choice| choice.0 == number)
            .cloned()
            .unwrap_or_else(|| {
                let choice = NumericChoice(number, tr!("unknown-value"));
                choices.insert(0, choice.clone());
                choice
            })
    });
    if !active {
        return text(
            selected
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        )
        .into();
    }
    pick_list(choices, selected, move |choice| {
        RconMessage::Input(field, choice.0.to_string())
    })
    .width(Fill)
    .into()
}

fn label_input<'a>(
    label: &str,
    value: impl Into<Element<'a, RconMessage>>,
) -> Element<'a, RconMessage> {
    column![text(tr!(label)).size(14), value.into()]
        .spacing(4)
        .width(Fill)
        .into()
}

pub fn update(state: &mut CsgoInventoryEditor, form: &mut RconForm, message: RconMessage) {
    use RconMessage::*;
    match message {
        Input(field, value) => {
            form.values.insert(field, value);
        }
        ToggleLog => form.log = !form.log,
        Disconnect => state.disconnect_rcon(),
        Connect if !state.is_live_rcon() && !state.is_connecting_rcon() => {
            match form.number::<u16>(Field::Port, &state.rcon_ui.port.to_string(), "rcon-port") {
                Ok(port) if port > 0 => {
                    state.rcon_ui.port = port;
                    state.rcon_ui.address = form
                        .value(Field::Address, &state.rcon_ui.address)
                        .trim()
                        .into();
                    state.rcon_ui.password =
                        form.value(Field::Password, &state.rcon_ui.password).into();
                    state.connect_rcon();
                }
                _ => state.status_message = Some(tr!("config-rcon-port-invalid")),
            }
        }
        message if state.is_live_rcon() && !state.is_sending_rcon_command() => {
            state.status_message = None;
            let result = match message {
                Raw => Ok(form
                    .value(Field::Raw, &state.rcon_ui.command_input)
                    .to_owned()),
                Quick(command) => Ok(command.into()),
                Give => manual_give(state, form),
                Remove => form
                    .number::<u64>(
                        Field::RemoveId,
                        &state.rcon_ui.remove_item_id,
                        "rcon-item-id",
                    )
                    .map(|id| format!("remove_item {id}")),
                Inventory(operation) => {
                    match inventory_request(form, operation) {
                        Ok(command) => state.send_inventory_rcon(command),
                        Err(error) => state.status_message = Some(error),
                    }
                    return;
                }
                Select(purpose) => {
                    select(state, form, purpose);
                    return;
                }
                _ => return,
            };
            match result {
                Ok(command) => state.send_rcon_command(&command),
                Err(error) => state.status_message = Some(error),
            }
        }
        _ => {}
    }
}

fn select(state: &mut CsgoInventoryEditor, form: &RconForm, purpose: SelectWindowPurpose) {
    let (title, header, label, options) = match purpose {
        SelectWindowPurpose::RconItemDef => (
            "select-item",
            "header-item-id",
            "header-item-name",
            state.create_item_select_list(),
        ),
        SelectWindowPurpose::RconPaintKit => {
            let result = form.number::<u32>(
                Field::DefIndex,
                &state.rcon_ui.give_def_index.to_string(),
                "rcon-defindex",
            );
            let Some(def) = state.record_result(result, "select paint kit") else {
                return;
            };
            state.rcon_ui.give_def_index = def;
            (
                "select-paintkit",
                "header-paintkit-id",
                "header-paintkit-name",
                state.create_skin_select_list_for_weapon(def),
            )
        }
        _ => return,
    };
    state.open_select_window(purpose, tr!(title), tr!(header), tr!(label), options);
}

fn inventory_request(
    form: &RconForm,
    operation: InventoryOperation,
) -> Result<InventoryCommand, String> {
    Ok(match operation {
        InventoryOperation::List => {
            let limit = form.value(Field::Limit, "");
            let limit = if limit.trim().is_empty() {
                None
            } else {
                Some(form.number(Field::Limit, "", "rcon-list-limit")?)
            };
            InventoryCommand::List { limit }
        }
        InventoryOperation::Find => InventoryCommand::Find {
            query: form.value(Field::Query, "").trim().into(),
        },
        InventoryOperation::Info => InventoryCommand::Info {
            item_id: form.number(Field::InfoId, "", "rcon-full-item-id")?,
        },
        InventoryOperation::InfoFor(item_id) => InventoryCommand::Info { item_id },
        InventoryOperation::Save => InventoryCommand::Save,
    })
}

fn manual_give(state: &CsgoInventoryEditor, form: &RconForm) -> Result<String, String> {
    use Field::*;
    let ui = &state.rcon_ui;
    let def_index = form.number(DefIndex, &ui.give_def_index.to_string(), "rcon-defindex")?;
    let count = form.number(Count, &ui.give_count.to_string(), "rcon-count")?;
    let mut item = crate::app::ItemTemplate::Empty.create_item(0, def_index);
    item.level = form.number(Level, &ui.give_level.to_string(), "level")?;
    item.quality = form.number(Quality, &ui.give_quality.to_string(), "quality-id")?;
    item.rarity = form.number(Rarity, &ui.give_rarity.to_string(), "rarity")?;
    item.custom_name = Some(form.value(Name, &ui.give_custom_name).to_owned());
    for (field, fallback, attribute) in [
        (Paint, &ui.give_paint, ItemAttribute::SkinPaintIndex),
        (Seed, &ui.give_seed, ItemAttribute::SkinPaintSeed),
        (Wear, &ui.give_wear, ItemAttribute::SkinPaintWear),
        (StatTrak, &ui.give_stattrak, ItemAttribute::StatTrakCount),
    ] {
        let value = form.value(field, fallback).trim();
        if !value.is_empty() {
            item.attributes.insert(attribute.id(), value.into());
        }
    }
    build_give_item_command(&item, count)
}

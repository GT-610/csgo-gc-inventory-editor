//! Inventory commands for the GT-610 csgo_gc client RCON endpoint.

use super::{RconClient, commands::quote_value};
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::str::FromStr;

pub const LIST_LIMIT_MAX: u32 = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryCommand {
    List {
        limit: Option<u32>,
    },
    Find {
        query: String,
    },
    /// The full GC ID returned by list_items or find_item.
    Info {
        item_id: u64,
    },
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSummary {
    pub id: u64,
    pub def_index: u32,
    pub name: String,
    pub quality: u32,
    pub rarity: u32,
    pub level: u32,
    pub custom_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemList {
    pub total: usize,
    /// Whether the response byte limit cut off one or more requested rows.
    /// `items.len()` can also be smaller than `total` because of the row limit.
    pub truncated: bool,
    pub items: Vec<ItemSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDetails {
    pub item: ItemSummary,
    pub inventory: u32,
    pub origin: u32,
    pub flags: u32,
    pub in_use: bool,
    /// Pairs of class and slot IDs.
    pub equipped: Vec<(u32, u32)>,
    pub attribute_total: usize,
    pub truncated: bool,
    /// Pairs of attribute definition ID and unescaped schema string value.
    pub attributes: Vec<(u32, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryResponse {
    Items(ItemList),
    Item(ItemDetails),
    Saved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryCommandError {
    InvalidLimit(u32),
    InvalidQuery,
    Transport(String),
    Server(String),
    InvalidResponse(&'static str),
}

impl Display for InventoryCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimit(limit) => write!(
                f,
                "list_items limit {limit} is outside 1..={LIST_LIMIT_MAX}"
            ),
            Self::InvalidQuery => {
                f.write_str("Enter a nonempty find_item query that fits in one RCON packet")
            }
            Self::Transport(message) => write!(f, "RCON request failed: {message}"),
            Self::Server(message) => f.write_str(message),
            Self::InvalidResponse(reason) => write!(f, "Invalid csgo_gc RCON response: {reason}"),
        }
    }
}

impl std::error::Error for InventoryCommandError {}

impl InventoryCommand {
    pub fn command(&self) -> Result<String, InventoryCommandError> {
        match self {
            Self::List { limit: None } => Ok("list_items".into()),
            Self::List { limit: Some(limit) } if (1..=LIST_LIMIT_MAX).contains(limit) => {
                Ok(format!("list_items {limit}"))
            }
            Self::List { limit: Some(limit) } => Err(InventoryCommandError::InvalidLimit(*limit)),
            Self::Find { query } => {
                if query.trim().is_empty() || query.contains('\0') {
                    return Err(InventoryCommandError::InvalidQuery);
                }
                let command = format!("find_item {}", quote_value(query));
                if command.len() > super::client::MAX_BODY_SIZE {
                    return Err(InventoryCommandError::InvalidQuery);
                }
                Ok(command)
            }
            Self::Info { item_id } => Ok(format!("item_info {item_id}")),
            Self::Save => Ok("save_inventory".into()),
        }
    }

    pub fn parse_response(&self, body: &str) -> Result<InventoryResponse, InventoryCommandError> {
        if body == "ERR" || body.starts_with("ERR ") {
            return Err(InventoryCommandError::Server(body.to_owned()));
        }
        if matches!(self, Self::Save) {
            return if body.trim_end() == "OK saved" {
                Ok(InventoryResponse::Saved)
            } else {
                Err(invalid("expected OK saved"))
            };
        }

        let records = tokenize_response(body)?;
        let (header, rows) = records.split_first().ok_or(invalid("missing OK header"))?;
        let (status, fields) = header.split_first().ok_or(invalid("missing OK header"))?;
        if status != "OK" {
            return Err(invalid("expected OK header"));
        }
        match self {
            Self::Find { .. } | Self::List { .. } => {
                parse_list(fields, rows).map(InventoryResponse::Items)
            }
            Self::Info { item_id } => {
                let details = parse_details(fields, rows)?;
                if details.item.id != *item_id {
                    return Err(invalid("unexpected item ID"));
                }
                Ok(InventoryResponse::Item(details))
            }
            Self::Save => unreachable!("save response handled above"),
        }
    }
}

impl RconClient {
    pub fn send_inventory_command(
        &mut self,
        request: &InventoryCommand,
    ) -> Result<InventoryResponse, InventoryCommandError> {
        let command = request.command()?;
        let response = self
            .send_command(&command)
            .map_err(InventoryCommandError::Transport)?;
        request.parse_response(&response)
    }
}

type Fields<'a> = HashMap<&'a str, &'a str>;

fn invalid(reason: &'static str) -> InventoryCommandError {
    InventoryCommandError::InvalidResponse(reason)
}

fn parse_list(header: &[String], rows: &[Vec<String>]) -> Result<ItemList, InventoryCommandError> {
    let header = parse_fields(header)?;
    let total = number(&header, "total")?;
    let shown: usize = number(&header, "shown")?;
    if shown != rows.len() || shown > total {
        return Err(invalid("item row count does not match the header"));
    }
    let items = rows
        .iter()
        .map(|row| parse_item(&tagged_fields(row, "item")?))
        .collect::<Result<_, _>>()?;
    Ok(ItemList {
        total,
        truncated: boolean(&header, "truncated")?,
        items,
    })
}

fn parse_item(fields: &Fields<'_>) -> Result<ItemSummary, InventoryCommandError> {
    Ok(ItemSummary {
        id: number(fields, "id")?,
        def_index: number(fields, "defindex")?,
        name: field(fields, "name")?.to_owned(),
        quality: number(fields, "quality")?,
        rarity: number(fields, "rarity")?,
        level: number(fields, "level")?,
        custom_name: fields.get("custom_name").map(|name| (*name).to_owned()),
    })
}

fn parse_details(
    header: &[String],
    rows: &[Vec<String>],
) -> Result<ItemDetails, InventoryCommandError> {
    let header = tagged_fields(header, "item")?;
    let attribute_total = number(&header, "attributes")?;
    let attribute_shown: usize = number(&header, "attr_shown")?;
    if attribute_shown != rows.len() || attribute_shown > attribute_total {
        return Err(invalid("attribute row count does not match the header"));
    }
    let mut equipped = Vec::new();
    let equipped_text = field(&header, "equipped")?;
    if equipped_text != "none" {
        for pair in equipped_text.split(',') {
            let (class, slot) = pair
                .split_once(':')
                .ok_or(invalid("invalid equipped class/slot"))?;
            equipped.push((
                class
                    .parse()
                    .map_err(|_| invalid("invalid equipped class"))?,
                slot.parse().map_err(|_| invalid("invalid equipped slot"))?,
            ));
        }
    }
    let attributes = rows
        .iter()
        .map(|row| {
            let fields = tagged_fields(row, "attr")?;
            Ok((
                number(&fields, "defindex")?,
                field(&fields, "value")?.to_owned(),
            ))
        })
        .collect::<Result<_, _>>()?;
    Ok(ItemDetails {
        item: parse_item(&header)?,
        inventory: number(&header, "inventory")?,
        origin: number(&header, "origin")?,
        flags: number(&header, "flags")?,
        in_use: boolean(&header, "in_use")?,
        equipped,
        attribute_total,
        truncated: boolean(&header, "truncated")?,
        attributes,
    })
}

fn tagged_fields<'a>(
    record: &'a [String],
    expected: &str,
) -> Result<Fields<'a>, InventoryCommandError> {
    match record.split_first() {
        Some((tag, fields)) if tag == expected => parse_fields(fields),
        _ => Err(invalid("unexpected row type")),
    }
}

fn parse_fields(tokens: &[String]) -> Result<Fields<'_>, InventoryCommandError> {
    let mut fields = HashMap::new();
    for token in tokens {
        let Some((key, value)) = token.split_once('=') else {
            return Err(invalid("expected key=value"));
        };
        if key.is_empty() || fields.insert(key, value).is_some() {
            return Err(invalid("empty or duplicate field name"));
        }
    }
    Ok(fields)
}

fn field<'a>(fields: &Fields<'a>, key: &'static str) -> Result<&'a str, InventoryCommandError> {
    fields.get(key).copied().ok_or_else(|| invalid(key))
}

fn number<T: FromStr>(fields: &Fields<'_>, key: &'static str) -> Result<T, InventoryCommandError> {
    field(fields, key)?.parse().map_err(|_| invalid(key))
}

fn boolean(fields: &Fields<'_>, key: &'static str) -> Result<bool, InventoryCommandError> {
    match field(fields, key)? {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(invalid(key)),
    }
}

/// In the fork's QuoteRconValue, only quotes and backslashes are escaped.
/// Whitespace, including newlines, can occur inside a quoted string value.
fn tokenize_response(body: &str) -> Result<Vec<Vec<String>>, InventoryCommandError> {
    let mut records = Vec::new();
    let mut row = Vec::new();
    let mut token = String::new();
    let mut chars = body.chars();
    let mut quoted = false;
    while let Some(character) = chars.next() {
        match character {
            '"' => quoted = !quoted,
            '\\' if quoted => match chars.next() {
                Some(escaped @ ('"' | '\\')) => token.push(escaped),
                _ => return Err(invalid("invalid quoted escape")),
            },
            character if character.is_ascii_whitespace() && !quoted => {
                if !token.is_empty() {
                    row.push(std::mem::take(&mut token));
                }
                if character == '\n' && !row.is_empty() {
                    records.push(std::mem::take(&mut row));
                }
            }
            character => token.push(character),
        }
    }
    if quoted {
        return Err(invalid("unterminated quoted value"));
    }
    if !token.is_empty() {
        row.push(token);
    }
    if !row.is_empty() {
        records.push(row);
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_ITEM_ID: u64 = 180_512_869_825;

    #[test]
    fn builds_commands_accepted_by_the_fork() {
        assert_eq!(
            InventoryCommand::List { limit: None }.command().unwrap(),
            "list_items"
        );
        assert_eq!(
            InventoryCommand::List { limit: Some(500) }
                .command()
                .unwrap(),
            "list_items 500"
        );
        assert_eq!(
            InventoryCommand::List { limit: Some(0) }.command(),
            Err(InventoryCommandError::InvalidLimit(0))
        );
        assert_eq!(
            InventoryCommand::List { limit: Some(501) }.command(),
            Err(InventoryCommandError::InvalidLimit(501))
        );
        let find = InventoryCommand::Find {
            query: r#"一把 \"好\" 枪\路径"#.into(),
        };
        assert_eq!(
            find.command().unwrap(),
            r#"find_item "一把 \\\"好\\\" 枪\\路径""#
        );
        assert_eq!(
            InventoryCommand::Info {
                item_id: FULL_ITEM_ID
            }
            .command()
            .unwrap(),
            "item_info 180512869825"
        );
        assert_eq!(InventoryCommand::Save.command().unwrap(), "save_inventory");
    }

    #[test]
    fn rejects_empty_nul_or_oversized_find_query() {
        for query in [
            "   ".into(),
            "weapon\0ak47".into(),
            "\\".repeat(super::super::client::MAX_BODY_SIZE),
        ] {
            assert_eq!(
                InventoryCommand::Find { query }.command(),
                Err(InventoryCommandError::InvalidQuery)
            );
        }
    }

    #[test]
    fn parses_list_and_find_totals_without_treating_the_row_limit_as_truncation() {
        let response = r#"OK total=75 shown=1 truncated=0
item id=180512869825 defindex=7 name="weapon_ak47" quality=4 rarity=6 level=1 custom_name="我的 \"AK\" \\路=径""#;
        for command in [
            InventoryCommand::List { limit: Some(1) },
            InventoryCommand::Find {
                query: "weapon".into(),
            },
        ] {
            let InventoryResponse::Items(list) = command.parse_response(response).unwrap() else {
                panic!("expected list")
            };
            assert_eq!(list.total, 75);
            assert!(!list.truncated);
            assert_eq!(list.items[0].id, FULL_ITEM_ID);
            assert_eq!(
                list.items[0].custom_name.as_deref(),
                Some(r#"我的 "AK" \路=径"#)
            );
        }
    }

    #[test]
    fn parses_item_info_with_quoted_multiline_attribute_and_truncation() {
        let response = "OK item id=180512869825 defindex=7 name=\"weapon_ak47\" quality=4 rarity=6 level=1 inventory=65 origin=2 flags=0 in_use=1 equipped=2:15,3:15 attributes=3 attr_shown=2 truncated=1\nattr defindex=111 value=\"我的\n枪\"\nattr defindex=8 value=\"0.123456789\"";
        let request = InventoryCommand::Info {
            item_id: FULL_ITEM_ID,
        };
        let InventoryResponse::Item(details) = request.parse_response(response).unwrap() else {
            panic!("expected item details")
        };
        assert_eq!(details.equipped, vec![(2, 15), (3, 15)]);
        assert!(details.in_use);
        assert!(details.truncated);
        assert_eq!(details.attribute_total, 3);
        assert_eq!(
            details.attributes,
            vec![(111, "我的\n枪".into()), (8, "0.123456789".into())]
        );
        assert!(
            InventoryCommand::Info {
                item_id: FULL_ITEM_ID + 1
            }
            .parse_response(response)
            .is_err()
        );
    }

    #[test]
    fn distinguishes_a_server_error_from_a_malformed_response() {
        assert_eq!(
            InventoryCommand::Save.parse_response("OK saved"),
            Ok(InventoryResponse::Saved)
        );
        assert_eq!(
            InventoryCommand::Save.parse_response("ERR save failed"),
            Err(InventoryCommandError::Server("ERR save failed".into()))
        );
        let list = InventoryCommand::List { limit: None };
        assert!(matches!(
            list.parse_response("OK total=2 shown=2 truncated=0"),
            Err(InventoryCommandError::InvalidResponse(_))
        ));
        assert!(matches!(
            list.parse_response("OK total=2 shown=0 truncated=0 name=\"oops"),
            Err(InventoryCommandError::InvalidResponse(_))
        ));
    }
}

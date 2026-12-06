use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VdfValue {
    String(String),
    Object(HashMap<String, VdfValue>),
}

impl VdfValue {
    pub fn as_string(&self) -> Option<&str> {
        match self {
            VdfValue::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&HashMap<String, VdfValue>> {
        match self {
            VdfValue::Object(o) => Some(o),
            _ => None,
        }
    }
}

pub struct VdfParser;

impl VdfParser {
    pub fn parse(content: &str) -> Result<HashMap<String, VdfValue>, VdfParseError> {
        Self::parse_internal(content, false).map(|(values, _)| values)
    }

    /// GC saves use literal backslashes and quoted keys. Reports duplicate keys
    /// because the editor's map cannot reproduce all occurrences on save.
    pub(crate) fn parse_gc(
        content: &str,
    ) -> Result<(HashMap<String, VdfValue>, Vec<String>), VdfParseError> {
        Self::parse_internal(content, true)
    }

    fn parse_internal(
        content: &str,
        gc: bool,
    ) -> Result<(HashMap<String, VdfValue>, Vec<String>), VdfParseError> {
        let content = content.strip_prefix('\u{feff}').unwrap_or(content);
        let mut parser = VdfTokenizer::new(content, gc);
        parser.skip_whitespace();

        let wrapped = !gc && parser.consume("{");
        let values = Self::parse_object(&mut parser, wrapped, 0)?;
        parser.skip_whitespace();
        if parser.position != parser.content.len() {
            return Err(VdfParseError {
                message: "Unexpected input after root object".to_string(),
                position: parser.position,
            });
        }
        Ok((values, parser.warnings))
    }

    fn parse_object(
        parser: &mut VdfTokenizer,
        expect_closing_brace: bool,
        depth: usize,
    ) -> Result<HashMap<String, VdfValue>, VdfParseError> {
        if depth > 128 {
            return Err(VdfParseError {
                message: "Object nesting exceeds the supported depth".to_string(),
                position: parser.position,
            });
        }
        let mut obj = HashMap::new();
        loop {
            parser.skip_whitespace();
            if parser.position == parser.content.len() || parser.peek("}") {
                break;
            }

            let position = parser.position;
            let key = parser.parse_key()?;
            parser.skip_whitespace();
            let value = if parser.consume("{") {
                VdfValue::Object(Self::parse_object(parser, true, depth + 1)?)
            } else {
                VdfValue::String(parser.parse_string()?)
            };

            if parser.gc && obj.contains_key(&key) {
                parser.warnings.push(format!(
                    "Duplicate VDF key '{key}' at byte {position}; saving could discard an entry"
                ));
            }
            match (obj.get_mut(&key), value) {
                (Some(VdfValue::Object(existing)), VdfValue::Object(new))
                    if expect_closing_brace || parser.gc =>
                {
                    existing.extend(new);
                }
                (_, value) => {
                    obj.insert(key, value);
                }
            }
        }
        if expect_closing_brace {
            parser.expect("}")?;
        }
        Ok(obj)
    }

    pub(crate) fn to_gc_string(value: &VdfValue) -> Result<String, VdfParseError> {
        validate_gc_value(value, 0)?;
        Ok(Self::to_string_internal(value, 0))
    }

    fn to_string_internal(value: &VdfValue, depth: usize) -> String {
        match value {
            VdfValue::String(s) => format!("\"{s}\""),
            VdfValue::Object(o) => {
                let indent_str = "\t".repeat(depth);
                let mut result = String::new();

                let mut keys: Vec<_> = o.keys().collect();

                const ITEM_FIELD_ORDER: &[&str] = &[
                    "inventory",
                    "def_index",
                    "level",
                    "quality",
                    "flags",
                    "origin",
                    "custom_name",
                    "in_use",
                    "rarity",
                    "attributes",
                    "equipped_state",
                ];

                // Mirrors Inventory::WriteToFile() in csgo_gc.
                const INVENTORY_ROOT_FIELD_ORDER: &[&str] = &[
                    "format_version",
                    "player_state",
                    "items",
                    "stats_subscription",
                    "seasonal_operations",
                    "default_equips",
                    "event_favorites",
                ];

                const CONFIG_FIELD_ORDER: &[&str] = &[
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

                const RANKS_FIELD_ORDER: &[&str] = &[
                    "competitive_rank",
                    "competitive_wins",
                    "wingman_rank",
                    "wingman_wins",
                    "dangerzone_rank",
                    "dangerzone_wins",
                ];

                const RARITY_ORDER: &[&str] = &["1", "2", "3", "4", "5", "6", "99"];

                let has_item_fields = o.keys().any(|k| ITEM_FIELD_ORDER.contains(&k.as_str()));

                let is_attributes_or_equipped =
                    o.keys().all(|k| k.parse::<u64>().is_ok()) && !has_item_fields;

                let is_root_level = depth == 0 && o.contains_key("items");

                let is_config_root =
                    depth == 0 && o.contains_key("ranks") && o.contains_key("rarity_weights");

                let is_ranks_object = depth == 1
                    && o.contains_key("competitive_rank")
                    && o.contains_key("competitive_wins");

                let is_rarity_weights = depth == 1 && o.contains_key("1") && o.contains_key("2");

                let is_item_object = has_item_fields
                    && o.keys().all(|k| {
                        ITEM_FIELD_ORDER.contains(&k.as_str()) || k.parse::<u64>().is_ok()
                    });

                if is_root_level {
                    Self::sort_keys_by_order(&mut keys, INVENTORY_ROOT_FIELD_ORDER);
                } else if is_config_root {
                    Self::sort_keys_by_order(&mut keys, CONFIG_FIELD_ORDER);
                } else if is_ranks_object {
                    Self::sort_keys_by_order(&mut keys, RANKS_FIELD_ORDER);
                } else if is_rarity_weights {
                    Self::sort_keys_by_order(&mut keys, RARITY_ORDER);
                } else if is_item_object {
                    Self::sort_keys_by_order(&mut keys, ITEM_FIELD_ORDER);
                } else if is_attributes_or_equipped {
                    keys.sort_by(|a, b| {
                        let a_num = a.parse::<u64>().unwrap_or(u64::MAX);
                        let b_num = b.parse::<u64>().unwrap_or(u64::MAX);
                        a_num.cmp(&b_num)
                    });
                } else {
                    keys.sort_by(|a, b| {
                        let a_num = a.parse::<u64>();
                        let b_num = b.parse::<u64>();
                        match (a_num, b_num) {
                            (Ok(a), Ok(b)) => a.cmp(&b),
                            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                            (Err(_), Err(_)) => a.cmp(b),
                        }
                    });
                }

                for key in keys {
                    let val = o.get(key).unwrap();
                    match val {
                        VdfValue::String(s) => {
                            result.push_str(&format!("{}\"{}\"\t\t\"{}\"\n", indent_str, key, s));
                        }
                        VdfValue::Object(_inner) => {
                            result.push_str(&format!(
                                "{}\"{}\"\n{}{{\n",
                                indent_str, key, indent_str
                            ));
                            result.push_str(&Self::to_string_internal(val, depth + 1));
                            result.push_str(&format!("{}}}\n", indent_str));
                        }
                    }
                }
                result
            }
        }
    }

    /// Orders `keys` by `order`, then alphabetically for keys `order` does not
    /// list. HashMap iteration order is not stable, so unknown keys are sorted
    /// by name to keep output deterministic across runs.
    fn sort_keys_by_order(keys: &mut [&String], order: &[&str]) {
        keys.sort_by(|a, b| {
            let a_idx = order
                .iter()
                .position(|&x| x == a.as_str())
                .unwrap_or(usize::MAX);
            let b_idx = order
                .iter()
                .position(|&x| x == b.as_str())
                .unwrap_or(usize::MAX);
            a_idx.cmp(&b_idx).then_with(|| a.cmp(b))
        });
    }
}

fn validate_gc_value(value: &VdfValue, depth: usize) -> Result<(), VdfParseError> {
    if depth > 128 {
        return Err(VdfParseError {
            message: "Object nesting exceeds the supported depth".to_string(),
            position: 0,
        });
    }
    match value {
        VdfValue::String(text) => validate_gc_text(text),
        VdfValue::Object(values) => {
            for (key, value) in values {
                validate_gc_text(key)?;
                validate_gc_value(value, depth + 1)?;
            }
            Ok(())
        }
    }
}

fn validate_gc_text(text: &str) -> Result<(), VdfParseError> {
    if text.contains(['"', '\0']) {
        Err(VdfParseError {
            message: "GC VDF cannot store quotation marks or NUL characters in a key or value"
                .to_string(),
            position: 0,
        })
    } else {
        Ok(())
    }
}

pub(crate) fn decode_escape(ch: char) -> Option<char> {
    match ch {
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        '"' => Some('"'),
        '\\' => Some('\\'),
        _ => None,
    }
}

pub(crate) fn get_string_from_obj(obj: &HashMap<String, VdfValue>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|v| v.as_string().map(|s| s.to_string()))
}

#[derive(Debug, PartialEq)]
pub struct VdfParseError {
    pub message: String,
    pub position: usize,
}

impl std::fmt::Display for VdfParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VDF Parse Error at position {}: {}",
            self.position, self.message
        )
    }
}

impl std::error::Error for VdfParseError {}

struct VdfTokenizer<'a> {
    content: &'a str,
    position: usize,
    gc: bool,
    warnings: Vec<String>,
}

impl<'a> VdfTokenizer<'a> {
    fn new(content: &'a str, gc: bool) -> Self {
        Self {
            content,
            position: 0,
            gc,
            warnings: Vec::new(),
        }
    }

    fn skip_whitespace(&mut self) {
        loop {
            match self.content.as_bytes().get(self.position) {
                Some(b' ' | b'\n' | b'\r' | b'\t') => self.position += 1,
                Some(b'/') if self.peek("//") => {
                    self.position = self.content[self.position..]
                        .find('\n')
                        .map_or(self.content.len(), |len| self.position + len);
                }
                _ => break,
            }
        }
    }

    fn peek(&self, s: &str) -> bool {
        self.content[self.position..].starts_with(s)
    }

    fn consume(&mut self, s: &str) -> bool {
        if self.peek(s) {
            self.position += s.len();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, s: &str) -> Result<(), VdfParseError> {
        self.skip_whitespace();
        if self.consume(s) {
            Ok(())
        } else {
            Err(VdfParseError {
                message: format!("Expected '{}'", s),
                position: self.position,
            })
        }
    }

    fn parse_key(&mut self) -> Result<String, VdfParseError> {
        self.skip_whitespace();

        if self.gc || self.peek("\"") {
            self.parse_string()
        } else {
            self.parse_unquoted_key()
        }
    }

    fn parse_unquoted_key(&mut self) -> Result<String, VdfParseError> {
        let start = self.position;

        while self.position < self.content.len() {
            let ch = self.content.as_bytes()[self.position];
            if ch == b'{' || ch == b'}' || ch == b' ' || ch == b'\t' || ch == b'\n' || ch == b'\r' {
                break;
            }
            self.position += 1;
        }

        let key = &self.content[start..self.position];
        if key.is_empty() {
            return Err(VdfParseError {
                message: "Expected key".to_string(),
                position: self.position,
            });
        }

        Ok(key.to_string())
    }

    fn parse_string(&mut self) -> Result<String, VdfParseError> {
        if !self.consume("\"") {
            return Err(VdfParseError {
                message: "Expected '\"'".to_string(),
                position: self.position,
            });
        }

        if self.gc {
            let start = self.position;
            let Some(len) = self.content[start..].find('"') else {
                return Err(VdfParseError {
                    message: "Unterminated string".to_string(),
                    position: start,
                });
            };
            let text = &self.content[start..start + len];
            if text.contains('\0') {
                return Err(VdfParseError {
                    message: "NUL in GC VDF string".to_string(),
                    position: start,
                });
            }
            self.position += len + 1;
            return Ok(text.to_owned());
        }

        let mut result = String::new();
        let mut escaped = false;

        while self.position < self.content.len() {
            // 必须按字符读取：把字节当成 char 会把 UTF-8 当 Latin-1 解码，
            // 多字节字符会被拆成每字节一个字符
            let ch = self.content[self.position..]
                .chars()
                .next()
                .expect("position is checked to be within bounds");
            let ch_len = ch.len_utf8();

            if escaped {
                result.push(decode_escape(ch).unwrap_or(ch));
                escaped = false;
                self.position += ch_len;
                continue;
            }

            match ch {
                '\\' => {
                    escaped = true;
                    self.position += 1;
                }
                '"' => {
                    self.position += 1;
                    return Ok(result);
                }
                _ => {
                    result.push(ch);
                    self.position += ch_len;
                }
            }
        }

        Err(VdfParseError {
            message: "Unterminated string".to_string(),
            position: self.position,
        })
    }
}

use crate::inventory::{Item, ItemAttribute};

/// csgo_gc's `ItemSchema::QualityTournament`; `IsValidQuality` accepts
/// `quality <= QUALITY_MAX`.
pub const QUALITY_MAX: u32 = 12;

/// csgo_gc's `ItemSchema::RarityImmortal`; `IsValidRarity` accepts
/// `rarity <= RARITY_MAX || rarity == RARITY_UNUSUAL`.
pub const RARITY_MAX: u32 = 7;

/// csgo_gc's `ItemSchema::RarityUnusual`, a valid rarity outside the range.
pub const RARITY_UNUSUAL: u32 = 99;

/// csgo_gc's `RconGiveItem` rejects a count outside this range.
pub const COUNT_MAX: u32 = 100;

/// True when csgo_gc's `IsValidQuality` accepts `quality`.
pub fn is_valid_quality(quality: u32) -> bool {
    quality <= QUALITY_MAX
}

/// True when csgo_gc's `IsValidRarity` accepts `rarity`.
pub fn is_valid_rarity(rarity: u32) -> bool {
    rarity <= RARITY_MAX || rarity == RARITY_UNUSUAL
}

/// Builds a `give_item` command csgo_gc's `RconGiveItem` accepts.
///
/// csgo_gc validates every parameter and answers `ERR invalid parameter <key>`
/// for anything out of range, so the checks live here rather than being
/// discovered at runtime.
pub fn build_give_item_command(item: &Item, count: u32) -> Result<String, String> {
    if !(1..=COUNT_MAX).contains(&count) {
        return Err(format!("count must be between 1 and {COUNT_MAX}"));
    }
    if !is_valid_quality(item.quality) {
        return Err(format!(
            "quality {} is out of range (csgo_gc accepts 0..={QUALITY_MAX})",
            item.quality
        ));
    }
    if !is_valid_rarity(item.rarity) {
        return Err(format!(
            "rarity {} is out of range (csgo_gc accepts 0..={RARITY_MAX} or {RARITY_UNUSUAL})",
            item.rarity
        ));
    }

    let mut parts = vec!["give_item".to_string(), item.def_index.to_string()];
    if count != 1 {
        parts.push(count.to_string());
    }

    parts.push(format!("level={}", item.level));
    parts.push(format!("quality={}", item.quality));
    parts.push(format!("rarity={}", item.rarity));

    if let Some(custom_name) = item.resolved_custom_name() {
        parts.push(format!("name={}", quote_value(custom_name)));
    }

    push_u32_attr(
        &mut parts,
        item,
        ItemAttribute::SkinPaintIndex.id(),
        "paint",
    )?;
    push_u32_attr(&mut parts, item, ItemAttribute::SkinPaintSeed.id(), "seed")?;
    // `wear` goes through TryParseFloat01 in csgo_gc: it must be within [0, 1].
    push_float01_attr(&mut parts, item, ItemAttribute::SkinPaintWear.id(), "wear")?;
    push_u32_attr(
        &mut parts,
        item,
        ItemAttribute::StatTrakCount.id(),
        "stattrak",
    )?;
    push_u32_attr(&mut parts, item, ItemAttribute::MusicID.id(), "music")?;
    push_u32_attr(
        &mut parts,
        item,
        ItemAttribute::SprayColor.id(),
        "spray_color",
    )?;
    push_u32_attr(
        &mut parts,
        item,
        ItemAttribute::SprayRemain.id(),
        "spray_remaining",
    )?;

    // Tournament attributes csgo_gc's give_item accepts. Ids are csgo_gc's
    // ItemSchema constants: AttributeTournamentEventId (137),
    // AttributeTournamentEventStageId (138), AttributeTournamentTeam0Id (139),
    // AttributeTournamentTeam1Id (140) and AttributeTournamentMvpAccountId (223).
    push_u32_attr(&mut parts, item, 137, "tournament_event")?;
    push_u32_attr(&mut parts, item, 138, "tournament_stage")?;
    push_u32_attr(&mut parts, item, 139, "tournament_team0")?;
    push_u32_attr(&mut parts, item, 140, "tournament_team1")?;
    push_u32_attr(&mut parts, item, 223, "tournament_mvp")?;

    for slot in 0..=5 {
        let base = 113 + slot * 4;
        push_u32_attr(&mut parts, item, base, &format!("sticker{slot}"))?;
        push_float01_attr(&mut parts, item, base + 1, &format!("sticker{slot}_wear"))?;
        push_float_attr(&mut parts, item, base + 2, &format!("sticker{slot}_scale"))?;
        push_float_attr(
            &mut parts,
            item,
            base + 3,
            &format!("sticker{slot}_rotation"),
        )?;
    }

    Ok(parts.join(" "))
}

pub fn build_remove_item_command(item_id: u64) -> String {
    format!("remove_item {item_id}")
}

/// Quotes a value for csgo_gc's `TokenizeRconCommand`, which understands
/// double quotes and backslash escapes.
pub fn quote_value(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn push_u32_attr(
    parts: &mut Vec<String>,
    item: &Item,
    attr_id: u32,
    key: &str,
) -> Result<(), String> {
    if let Some(value) = item.attributes.get(&attr_id) {
        let parsed = parse_u32_attr(value, key)?;
        parts.push(format!("{key}={parsed}"));
    }
    Ok(())
}

fn push_float_attr(
    parts: &mut Vec<String>,
    item: &Item,
    attr_id: u32,
    key: &str,
) -> Result<(), String> {
    if let Some(value) = item.attributes.get(&attr_id) {
        let parsed = parse_f32_attr(value, key)?;
        parts.push(format!("{key}={parsed}"));
    }
    Ok(())
}

/// Pushes a float csgo_gc parses with `TryParseFloat01`, i.e. one that must
/// fall within `[0, 1]`.
fn push_float01_attr(
    parts: &mut Vec<String>,
    item: &Item,
    attr_id: u32,
    key: &str,
) -> Result<(), String> {
    if let Some(value) = item.attributes.get(&attr_id) {
        let parsed = parse_f32_attr(value, key)?;
        if !(0.0..=1.0).contains(&parsed) {
            return Err(format!(
                "{key} must be between 0 and 1, got {parsed} (csgo_gc rejects it)"
            ));
        }
        parts.push(format!("{key}={parsed}"));
    }
    Ok(())
}

/// Parses a float the way csgo_gc's `TryParseFloat` does: the whole string must
/// be consumed and the result must be finite.
fn parse_f32_attr(value: &str, key: &str) -> Result<f32, String> {
    let parsed = value
        .parse::<f32>()
        .map_err(|_| format!("invalid parameter {key}"))?;
    if !parsed.is_finite() {
        return Err(format!("invalid parameter {key}"));
    }
    Ok(parsed)
}

/// Parses an integer attribute the way csgo_gc's `TryParseNumber` does:
/// `std::from_chars`, which accepts only a plain decimal integer and must
/// consume the whole string.
///
/// csgo_gc stores some integer attributes in a float slot, but it writes them
/// with `max_digits10` precision, so a round-tripped value can arrive as
/// `"38.0"`. Such a value is accepted when it is integral and exactly
/// representable; anything that would lose precision is rejected rather than
/// silently rounded.
fn parse_u32_attr(value: &str, key: &str) -> Result<u32, String> {
    if let Ok(parsed) = value.parse::<u32>() {
        return Ok(parsed);
    }

    // Integral float notation such as "38.0". Parse as f64 first: f32 would
    // round the text before any check could see it, so `16777217.0` would
    // become `16777216` and the round-trip test would agree with itself.
    let exact = value
        .parse::<f64>()
        .map_err(|_| format!("invalid parameter {key}"))?;
    if !exact.is_finite() || exact < 0.0 || exact.fract() != 0.0 || exact >= 4294967296.0 {
        return Err(format!("invalid parameter {key}"));
    }

    let as_u32 = exact as u32;
    // The text must name this integer exactly...
    if as_u32 as f64 != exact {
        return Err(format!(
            "invalid parameter {key}: {value} cannot be represented exactly"
        ));
    }
    // ...and f32 must be able to hold it, because csgo_gc stores some integer
    // attributes in a float slot and would round it there.
    if as_u32 as f32 as f64 != exact {
        return Err(format!(
            "invalid parameter {key}: {value} cannot be represented exactly"
        ));
    }
    Ok(as_u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::ATTRIBUTE_CUSTOM_NAME;

    fn item_with(attributes: &[(u32, &str)]) -> Item {
        Item {
            id: 1,
            inventory: 1,
            def_index: 7,
            level: 1,
            quality: 4,
            rarity: 0,
            attributes: attributes
                .iter()
                .map(|(id, value)| (*id, (*value).to_string()))
                .collect(),
            ..Item::default()
        }
    }

    #[test]
    fn rejects_a_count_outside_csgo_gc_range() {
        let item = item_with(&[]);
        assert!(build_give_item_command(&item, 0).is_err());
        assert!(build_give_item_command(&item, 101).is_err());
        assert!(build_give_item_command(&item, 1).is_ok());
        assert!(build_give_item_command(&item, 100).is_ok());
    }

    #[test]
    fn rejects_quality_and_rarity_csgo_gc_would_reject() {
        let mut item = item_with(&[]);
        item.quality = QUALITY_MAX + 1;
        assert!(build_give_item_command(&item, 1).is_err());

        item.quality = QUALITY_MAX;
        assert!(build_give_item_command(&item, 1).is_ok());

        let mut item = item_with(&[]);
        item.rarity = RARITY_MAX + 1;
        assert!(build_give_item_command(&item, 1).is_err());

        item.rarity = RARITY_UNUSUAL;
        assert!(build_give_item_command(&item, 1).is_ok());

        item.rarity = RARITY_MAX;
        assert!(build_give_item_command(&item, 1).is_ok());
    }

    #[test]
    fn rejects_wear_outside_zero_to_one() {
        // csgo_gc parses `wear` with TryParseFloat01 and answers
        // `ERR invalid parameter wear` for anything above 1.
        let too_worn = item_with(&[(ItemAttribute::SkinPaintWear.id(), "1.5")]);
        let error = build_give_item_command(&too_worn, 1).unwrap_err();
        assert!(error.contains("wear"), "{error}");

        let negative = item_with(&[(ItemAttribute::SkinPaintWear.id(), "-0.1")]);
        assert!(build_give_item_command(&negative, 1).is_err());

        let at_limit = item_with(&[(ItemAttribute::SkinPaintWear.id(), "1")]);
        assert!(build_give_item_command(&at_limit, 1).is_ok());

        let zero = item_with(&[(ItemAttribute::SkinPaintWear.id(), "0")]);
        assert!(build_give_item_command(&zero, 1).is_ok());
    }

    #[test]
    fn rejects_sticker_wear_outside_zero_to_one() {
        let item = item_with(&[(114, "2")]);
        let error = build_give_item_command(&item, 1).unwrap_err();
        assert!(error.contains("sticker0_wear"), "{error}");
    }

    #[test]
    fn sticker_scale_and_rotation_accept_any_finite_float() {
        // csgo_gc parses these with TryParseFloat, not TryParseFloat01.
        let item = item_with(&[(115, "2.5"), (116, "-45")]);
        let command = build_give_item_command(&item, 1).expect("scale/rotation are unconstrained");
        assert!(command.contains("sticker0_scale=2.5"));
        assert!(command.contains("sticker0_rotation=-45"));
    }

    #[test]
    fn rejects_non_finite_floats() {
        for value in ["inf", "-inf", "NaN"] {
            let item = item_with(&[(115, value)]);
            assert!(
                build_give_item_command(&item, 1).is_err(),
                "{value} must be rejected"
            );
        }
    }

    #[test]
    fn tournament_parameters_are_emitted_when_present() {
        let item = item_with(&[(137, "11"), (138, "2"), (223, "765611980")]);
        let command = build_give_item_command(&item, 1).expect("valid");
        assert!(command.contains("tournament_event=11"));
        assert!(command.contains("tournament_stage=2"));
        assert!(command.contains("tournament_mvp=765611980"));
    }

    #[test]
    fn an_in_range_float_that_f32_would_round_is_rejected() {
        // 16777217 is exactly 2^24 + 1, the first integer f32 cannot hold.
        let item = item_with(&[(223, "16777217.0")]);
        let error = build_give_item_command(&item, 1).unwrap_err();
        assert!(error.contains("cannot be represented exactly"), "{error}");

        // 16777216 is exactly representable, so it stays valid.
        let item = item_with(&[(223, "16777216.0")]);
        assert!(build_give_item_command(&item, 1).is_ok());

        // A value small enough to be exact keeps working.
        let item = item_with(&[(223, "38.0")]);
        assert!(build_give_item_command(&item, 1).is_ok());
    }

    #[test]
    fn an_account_id_too_large_for_u32_is_rejected_not_rounded() {
        // A 64-bit Steam account id does not fit the uint32 the attribute holds.
        // Rounding it silently would send the wrong value to csgo_gc.
        let item = item_with(&[(223, "76561198000000000")]);
        assert!(build_give_item_command(&item, 1).is_err());
    }

    #[test]
    fn a_u32_value_that_f32_cannot_hold_exactly_is_rejected() {
        // 4294967295 is u32::MAX but f32 rounds it to 4294967296.
        let item = item_with(&[(137, "4294967295.0")]);
        assert!(build_give_item_command(&item, 1).is_err());
    }

    #[test]
    fn integral_floats_are_accepted_for_integer_attributes() {
        let item = item_with(&[(ItemAttribute::SkinPaintIndex.id(), "38.0")]);
        let command = build_give_item_command(&item, 1).expect("valid");
        assert!(command.contains("paint=38"));
    }

    #[test]
    fn fractional_values_are_rejected_for_integer_attributes() {
        let item = item_with(&[(ItemAttribute::SkinPaintIndex.id(), "38.5")]);
        assert!(build_give_item_command(&item, 1).is_err());
    }

    #[test]
    fn custom_name_comes_from_attribute_111() {
        let mut item = item_with(&[(ATTRIBUTE_CUSTOM_NAME, "My Name")]);
        item.custom_name = Some("legacy".to_string());
        let command = build_give_item_command(&item, 1).expect("valid");
        assert!(
            command.contains("name=\"My Name\""),
            "attribute 111 must win: {command}"
        );
    }

    #[test]
    fn a_name_with_spaces_stays_one_token() {
        let item = item_with(&[(ATTRIBUTE_CUSTOM_NAME, "two words")]);
        let command = build_give_item_command(&item, 1).expect("valid");
        assert!(command.contains("name=\"two words\""));
    }

    #[test]
    fn an_empty_name_is_omitted() {
        let item = item_with(&[(ATTRIBUTE_CUSTOM_NAME, "")]);
        let command = build_give_item_command(&item, 1).expect("valid");
        assert!(!command.contains("name="), "{command}");
    }

    #[test]
    fn count_is_only_sent_when_not_one() {
        let item = item_with(&[]);
        assert!(
            !build_give_item_command(&item, 1)
                .unwrap()
                .contains("give_item 7 1 ")
        );
        assert!(
            build_give_item_command(&item, 3)
                .unwrap()
                .contains("give_item 7 3 ")
        );
    }
}

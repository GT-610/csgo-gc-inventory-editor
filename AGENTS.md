# Code Standards and Design Goals for LLM Agents

## Item Identification System

Two distinct identifiers per item:

1. **`id` (u64)** - Unique item identifier (root key from VDF)
   - Must be unique among the items currently in the inventory
   - When creating: `Inventory::try_next_item_id()` (`max(live_ids) + 1`).
     If it returns `None`, the editor cannot allocate another ID.
   - `inventory.txt` keys are the **high 32 bits** of csgo_gc's 64-bit item id
     (`Inventory::HighItemId`); csgo_gc rebuilds the low half from the account id.
     Valid keys are `1..=0xEFFFFFFF`: zero requests allocation and the fork
     reserves full IDs with a top nibble of `0xF` for default items.
   - **Live uniqueness is the only invariant.** `inventory.txt` has no field
     csgo_gc would preserve for a high-water mark, so the editor cannot reserve a
     removed item's id without inventing state the fork would drop on its next
     save. Deleting the highest item therefore frees its id for reuse, exactly
     as csgo_gc's own `max + 1` allocation does. Do not add a tombstone or
     counter field to the file: csgo_gc does not read it back.

2. **`inventory` (u64)** - Inventory position/status field
   - **Bit 30 = 1** (`0x40000000`): Unacknowledged item (new, needs player ack).
     The low bits carry csgo_gc's `UnacknowledgedType` enum, so the whole value is
     `type | (1 << 30)` — see `InventoryUnacknowledged()` in `gc_const_csgo.h`.
   - **Bit 30 = 0**: Acknowledged item position (for sorting/display, can duplicate)
   - When creating: `INVENTORY_UNACKNOWLEDGED_INVALID` (`0x40000000`), matching
     csgo_gc's own `CreateItem(..., UnacknowledgedInvalid)`. **Do not** use
     `max(existing_inventory) + 1` for a new item: an unacknowledged value is a
     flag, not a position, so the max would be a meaningless `0x40000000 + n`.
   - For an acknowledged item, use `Inventory::next_inventory_position()`, which
     takes the max over acknowledged items only.
   - The client clears bit 30 by sending `CMsgSetItemPositions` with a real
     position; csgo_gc then replaces the whole value.

## Data Integrity Rules

`inventory.txt` and `config.txt` hold more than the fields this editor models.
Saving must never drop what it does not understand.

- **Preserve unknown keys.** `Inventory::passthrough`, `Item::passthrough` and
  `Config::passthrough` keep every unmodelled key verbatim. Dropping
  `player_state` resets level/XP, `stats_subscription` restarts the recurring
  subscription, `seasonal_operations` clears season progress, `event_favorites`
  clears favourites, and `prime_status` / `item_schema_path` change GC behaviour.
- **Never write placeholder defaults over a real file.** `ConfigLoader::save()`
  refuses a `Config` that was not read from disk (`loaded_from_file`).
- **Never write a default for a key the file did not have.** `Config::present`,
  `present_ranks` and `present_rcon` record which keys the file contained.
  `Config::default()` fills the form for display, but writing those placeholders
  back would invent keys, and csgo_gc's default for an omitted key need not
  match the placeholder. An explicit user edit **may** add its key: the settings
  page calls `touch`, `touch_rank` or `touch_rcon` on every edit, which records
  the key as present so the change is not silently dropped. `save_against`
  writes only keys recorded as present.
- **Do not invent `rarity_weights`.** `Config::rarity_weights` is `None` when the
  file has none, so csgo_gc's own defaults stay implicit.
- **A malformed item must not abort the load.** Use
  `InventoryLoader::parse_from_str_with_warnings()` and surface the warnings.
  Do not save when any entries were skipped or could not be represented.
- **Save against the loaded snapshot.** Use `save_if_unchanged()` to stage a
  sibling file and replace only when the destination still matches the snapshot.
- **Custom names live in attribute 111** (`ATTRIBUTE_CUSTOM_NAME`). csgo_gc no
  longer writes the `custom_name` field; it only reads it as a migration fallback.
  `Item::resolved_custom_name()` applies the same precedence.

## Development Workflow

After code changes:

1. **Clippy**: `cargo clippy -- -D warnings` (fix all)
2. **Format**: `cargo fmt` (after Clippy passes)
3. **Build**: `cargo build` (no release unless required)
4. **Tests**: `cargo test` — data-format changes need a load/save round-trip test

## Project-Specific Rules

- **Always use `item.id`** for unique identification (detail windows, edit states, save/delete, caching)
- **Never use `item.inventory`** as identifier - it's position/status, not identity
- **Creating new items**: `id` from `try_next_item_id()`, `inventory` from `INVENTORY_UNACKNOWLEDGED_INVALID`
- **Never run `cargo clean`** - deletes required external files (`csgo`, `csgo_gc`)
- **Always use latest library versions**, follow Rust 2024 Edition

## File Structure

- `src/inventory/` - Data models and parsing
- `src/ui/` - iced views and message handlers
- `src/app.rs` - Main application state/logic
- `src/main.rs` - Desktop entry point

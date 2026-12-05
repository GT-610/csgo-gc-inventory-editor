[简体中文](README_zh-CN.md)

# CSGO GC Inventory Editor

A portable desktop editor for the [GT-610/csgo-gc](https://github.com/GT-610/csgo-gc) inventory and configuration files. The editor is designed to run directly from the game directory without an installer.

## Download and run

Download the ZIP for your operating system and CPU from the [latest rolling release](https://github.com/GT-610/csgo-gc-inventory-editor/releases/tag/release). Extract the ZIP into the game directory containing `csgo/` and `csgo_gc/`, then run the editor executable from there.

The editor reads game data relative to its executable and writes only the inventory, config, and editor data it is asked to update. It does not patch the game executable or require administrator privileges. Back up important files before editing, and avoid editing the same files in the game and editor at the same time.

See [portable packaging notes](docs/PACKAGING.md) for package contents and build details.

## Features

- Browse, search, and edit inventory items, including item definitions, rarity, quality, custom names, and attributes.
- Create items from weapon, case, and music-kit templates.
- Manage Storage Unit contents with account and capacity checks.
- Connect to the fork's Source RCON server to list, find, inspect, add, remove, and save items.
- Edit supported `config.txt` fields while preserving unmodelled inventory and config data.
- English and Simplified Chinese interface, light/dark/system themes, and optional online game-data updates.
- Snapshot-checked, atomic file saves help prevent overwriting changes made by another process.

## Supported platforms

Portable builds are provided for:

- Windows x64
- macOS Intel (x86-64)
- macOS Apple Silicon (ARM64)
- Linux x64 on glibc-based systems with an X11 or Wayland desktop session

The interface uses CPU rendering and the operating system's own fonts; it does not require a particular GPU API such as DirectX, Metal, or Vulkan, and it does not bundle a font. Text in any script renders through the system font stack, so custom item names work regardless of language. macOS builds are unsigned, so macOS may require you to approve opening the downloaded application.

## Build and test

Install the stable Rust toolchain and the platform dependencies described in [portable packaging notes](docs/PACKAGING.md). From the repository root:

```bash
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Build a release package for your platform with `scripts/package.py`; see the packaging notes for the Windows example and CI matrix.

## License

The project is licensed under the [MIT License](LICENSE).

## Contributing

Issues and pull requests are welcome in this repository.

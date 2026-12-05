[简体中文](README_zh-CN.md)

# CSGO GC Editor

A portable desktop editor for inventory and config files from the [GT-610 CS:GO GC fork](https://github.com/GT-610/csgo-gc). Builds target Windows x64, Intel and Apple Silicon macOS, and Linux x64. The interface uses iced and tiny-skia for CPU rendering.

## Run the editor

1. Extract the ZIP for your OS directly into the game directory containing `csgo/` and `csgo_gc/`.
2. Close the game before offline edits and keep a backup of the inventory and config.
3. Launch the executable from the game directory. For authenticated live editing, use the RCON tab.

## Features

- Search and edit inventory, including item names, skins, stickers, graffiti, and other item attributes.
- Create weapons, cases, keys, and music kits from templates.
- View Storage Unit contents and deposit or withdraw items in the offline inventory.
- Edit GC player statistics and configuration. Partial or failed inventory loads are read-only, and offline saves check for changes made on disk.
- Connect to RCON to list, find, inspect, give, remove, or save items on the running GC.
- Switch between English and Simplified Chinese, or load optional online game metadata.

## Build

Run `cargo build --locked` for a development binary or `cargo build --locked --release` for an optimized binary. Place the binary in your game directory to launch it. See [portable packaging](docs/PACKAGING.md) for commands and platform requirements.

## License

The application uses the [MIT License](LICENSE). Its embedded font is a subset of [Fusion-JetBrainsMapleMono](https://github.com/SpaceTimee/Fusion-JetBrainsMapleMono) under the [SIL Open Font License 1.1](assets/OFL.txt).

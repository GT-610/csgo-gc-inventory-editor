[简体中文](README_zh-CN.md)

# CSGO GC Inventory Editor

A portable desktop editor for the [GT-610/csgo-gc](https://github.com/GT-610/csgo-gc) inventory and configuration files. The editor runs directly from the game directory and needs no installer.

## Download and run

Download the ZIP for your operating system and CPU from the [latest rolling release](https://github.com/GT-610/csgo-gc-inventory-editor/releases/tag/release).

Extract the ZIP directly into the game directory that contains `csgo/` and `csgo_gc/`, so the executable sits next to those folders, then run it from there. The editor locates game data relative to its own executable.

The archive contains the editor executable and the MIT license notice under `csgo_gc/editor/licenses/`. It ships no game files, no inventory or config, and no user settings or caches. The editor writes local settings and optional downloaded metadata under `csgo_gc/editor/` only when you use those features.

Back up your inventory and config before editing, and avoid editing the same files in the game and the editor at the same time. The editor saves through a temporary file and refuses to overwrite a file that changed on disk since it was loaded.

## Features

- Browse, search, and edit inventory items, including item definitions, rarity, quality, custom names, and attributes.
- Create items from weapon, case, and music-kit templates.
- Select and add multiple skins in one batch; the single-item skin picker lists only the paint kits the online catalog maps to the selected weapon, and an opt-in setting lists every paint kit so a weapon can borrow another weapon's skin (these render scrambled in game, and the setting is off by default).
- Manage Storage Unit contents with account and capacity checks.
- Connect to the fork's Source RCON server to list, find, inspect, add, remove, and save items.
- Edit supported `config.txt` fields while preserving unmodelled inventory and config data.
- English and Simplified Chinese interface, light/dark/system themes, and optional online game-data updates.

## Supported platforms

- Windows x64
- macOS Intel (x86-64)
- macOS Apple Silicon (ARM64)
- Linux x64 on glibc-based systems with an X11 or Wayland desktop session

The interface uses CPU rendering and the fonts already installed on your system; it does not require a particular GPU API such as DirectX, Metal, or Vulkan, and it bundles no font of its own. Rendering therefore needs an installed font that covers the text: Windows and macOS already include CJK coverage, while Linux needs a CJK-capable font such as Noto Sans CJK for the Simplified Chinese interface.

The macOS builds are unsigned, so macOS may ask you to confirm before opening a downloaded build. On macOS and Linux, keep the executable bit when extracting, or restore it with `chmod +x csgo-inventory-editor`.

## Build from source

Install the stable Rust toolchain with [rustup](https://rustup.rs), then clone the repository:

```bash
git clone https://github.com/GT-610/csgo-gc-inventory-editor
cd csgo-gc-inventory-editor
```

Build an optimized binary with `cargo build --locked --release`. The result is `target/release/csgo-inventory-editor`, or `csgo-inventory-editor.exe` on Windows. Copy that file into the game directory, next to `csgo/` and `csgo_gc/`, and run it from there. A debug build works the same way via `cargo build --locked`.

### Platform requirements

- **Windows x64**: the Visual Studio C++ build tools, which provide the MSVC linker. To produce a binary that runs without the Visual C++ redistributable, build with the static C runtime:
  ```powershell
  $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
  cargo build --locked --release
  ```
- **macOS**: the Xcode command line tools (`xcode-select --install`). The build is unsigned; sign it yourself if you need to distribute it.
- **Linux x64**: a C toolchain plus the development packages for Fontconfig, Wayland, X11/XCB, and xkbcommon. On Debian or Ubuntu:
  ```bash
  sudo apt-get install pkg-config libfontconfig1-dev libwayland-dev \
    libx11-xcb-dev libxkbcommon-x11-dev
  ```

### Tests and lints

```bash
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --all -- --check
```

## License

The project is licensed under the [MIT License](LICENSE).

## Contributing

Issues and pull requests are welcome in this repository.

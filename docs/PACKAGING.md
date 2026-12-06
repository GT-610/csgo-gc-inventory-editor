# Portable packages

Download the ZIP for your OS and CPU from the GitHub Actions run. Open the downloaded Actions artifact to find the portable ZIP. Extract the contents of that ZIP directly into the game directory that contains `csgo/` and `csgo_gc/`, then run the editor from that directory. The editor locates game data relative to the executable. Test a new build against a copy of the game directory and its saves.

The ZIP contains the editor executable at the archive root and the MIT license notice in `csgo_gc/editor/licenses/`. The English and Simplified Chinese UI strings are embedded. The editor does not bundle a font: it renders with the operating system's installed fonts, and iced falls back through them per glyph. **Rendering therefore requires an installed font that covers the text.** Windows and macOS ship the required coverage, including CJK. On Linux, a Fontconfig font set is required, and the Simplified Chinese interface additionally needs a CJK-capable font such as Noto Sans CJK; with Latin-only fonts installed, Chinese text has no glyphs to fall back to. The editor reads game assets from the installation. It writes local settings and optional downloaded metadata under `csgo_gc/editor/` as needed. The package whitelist excludes game files, inventory, config, user settings, and caches.

## Build and package on Windows

Use stable Rust with the x86-64 MSVC target, the Visual Studio C++ build tools, and Python 3.8 or newer on the packaging machine. From the repository root in PowerShell, run the following commands. The Cargo setting statically links the MSVC C runtime for the release executable.

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --locked --release --target x86_64-pc-windows-msvc
python scripts/package.py --target x86_64-pc-windows-msvc --binary target/x86_64-pc-windows-msvc/release/csgo-inventory-editor.exe
python -m zipfile -t dist/csgo-inventory-editor-x86_64-pc-windows-msvc.zip
```

The script reads an existing binary and writes `dist/csgo-inventory-editor-<target>.zip`. If you omit `--binary`, it looks in the repository's `target/release/` directory. Specify `--binary` for an explicit Cargo target or a custom `CARGO_TARGET_DIR`. Pass `--output` to choose a different ZIP path.

## CI

Each runner uses a native stable Rust toolchain and a committed Cargo lockfile. The matrix runs tests, Clippy, and a release build for Windows x64, Intel macOS, Apple Silicon macOS, and Linux x64 on `windows-latest`, `macos-15`, and `ubuntu-latest`. A single `macos-15` runner (Apple Silicon) builds both macOS targets: it builds `aarch64-apple-darwin` natively and cross-compiles `x86_64-apple-darwin`, which halves macOS runner usage. Because iced loads system fonts, Linux needs a working Fontconfig font set in addition to the Wayland/X11 development packages. Linux users need a compatible glibc-based system and a graphical Wayland or X11 session. ZIP extraction on macOS and Linux should preserve the executable bit, or it can be restored with `chmod +x csgo-inventory-editor`. The macOS package is an unsigned command-line launcher for the GUI. CI checks builds and ZIP integrity. GUI launch and extraction into an actual game installation are manual checks.

Feature-branch and pull-request runs provide portable ZIPs through Actions artifacts. The rolling Release workflow consumes the same artifacts after a successful push build on `main` in this repository.

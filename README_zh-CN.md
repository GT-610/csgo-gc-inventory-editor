[English](README.md)

# CSGO GC 库存编辑器

面向 [GT-610/csgo-gc](https://github.com/GT-610/csgo-gc) 的便携式桌面编辑器，用于管理游戏 GC 的库存和配置文件。无需安装，可直接从游戏目录运行。

## 下载与运行

从[最新滚动发行版](https://github.com/GT-610/csgo-gc-inventory-editor/releases/tag/release)下载适用于你的操作系统和 CPU 架构的 ZIP。

将 ZIP 直接解压到同时包含 `csgo/` 和 `csgo_gc/` 的游戏目录，使可执行文件与这两个文件夹同级，然后从该目录运行。编辑器会根据自身可执行文件的位置查找游戏数据。

压缩包内只有编辑器可执行文件，以及 `csgo_gc/editor/licenses/` 下的 MIT 许可证说明。它不包含游戏文件、库存、配置、用户设置或缓存。只有在你使用相应功能时，编辑器才会在 `csgo_gc/editor/` 下写入本地设置和可选的下载数据。

编辑前请备份库存和配置，并避免游戏和编辑器同时修改同一文件。编辑器通过临时文件保存，并且在磁盘上的文件自加载后已被改动时拒绝覆盖。

## 功能

- 浏览、搜索和编辑库存物品，包括物品定义、稀有度、品质、自定义名称和属性。
- 使用武器、武器箱和音乐盒模板创建物品。
- 多选并批量添加皮肤；单件编辑的皮肤列表只列出在线目录中属于该武器的涂装，另外提供一个默认关闭的开关，开启后可列出全部涂装，让武器借用其它武器的皮肤（这类物品在游戏内会贴图错乱）。
- 管理储物单元内容，并校验账户和容量。
- 连接此 fork 的 Source RCON 服务，列出、查找、检查、添加、移除并保存物品。
- 编辑界面支持的 `config.txt` 字段，同时保留编辑器未建模的库存和配置数据。
- 支持英语和简体中文界面、浅色/深色/跟随系统主题，以及可选的在线游戏数据更新。

## 支持平台

- Windows x64
- macOS Intel（x86-64）
- macOS Apple Silicon（ARM64）
- Linux x64（基于 glibc，并需要 X11 或 Wayland 桌面会话）

界面使用 CPU 渲染，并直接使用系统中已安装的字体；不依赖 DirectX、Metal 或 Vulkan 等特定 GPU API，也不内置字体。因此渲染需要系统字体覆盖相应文字：Windows 和 macOS 已自带中日韩字形，Linux 若要显示简体中文界面则需要安装支持中日韩的字体（例如 Noto Sans CJK）。

macOS 构建未签名，系统可能会要求你确认后才能打开下载的应用。在 macOS 和 Linux 上解压时请保留可执行权限，或用 `chmod +x csgo-inventory-editor` 恢复。

## 从源码构建

使用 [rustup](https://rustup.rs) 安装 stable Rust 工具链，然后克隆仓库：

```bash
git clone https://github.com/GT-610/csgo-gc-inventory-editor
cd csgo-gc-inventory-editor
```

运行 `cargo build --locked --release` 构建优化版本，产物为 `target/release/csgo-inventory-editor`（Windows 上为 `csgo-inventory-editor.exe`）。将该文件复制到游戏目录，与 `csgo/` 和 `csgo_gc/` 同级，然后从该目录运行。调试版本用 `cargo build --locked` 构建，用法相同。

### 平台依赖

- **Windows x64**：需要 Visual Studio C++ 生成工具（提供 MSVC 链接器）。若希望产物无需安装 Visual C++ 运行库即可运行，请以静态 C 运行库构建：
  ```powershell
  $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
  cargo build --locked --release
  ```
- **macOS**：需要 Xcode 命令行工具（`xcode-select --install`）。构建产物未签名，如需分发请自行签名。
- **Linux x64**：需要 C 工具链，以及 Fontconfig、Wayland、X11/XCB 和 xkbcommon 的开发包。Debian 或 Ubuntu 上可执行：
  ```bash
  sudo apt-get install pkg-config libfontconfig1-dev libwayland-dev \
    libx11-xcb-dev libxkbcommon-x11-dev
  ```

### 测试与代码检查

```bash
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --all -- --check
```

## 许可证

本项目采用 [MIT 许可证](LICENSE)。

## 贡献

欢迎在本仓库提交 issue 或 pull request。

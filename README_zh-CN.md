[English](README.md)

# CSGO GC 库存编辑器

面向 [GT-610/csgo-gc](https://github.com/GT-610/csgo-gc) 的便携式桌面编辑器，用于管理游戏 GC 的库存和配置文件。无需安装，可直接从游戏目录运行。

## 下载与运行

从[最新滚动发行版](https://github.com/GT-610/csgo-gc-inventory-editor/releases/tag/release)下载适用于操作系统和 CPU 架构的 ZIP。将 ZIP 解压到同时包含 `csgo/` 和 `csgo_gc/` 的游戏目录，然后从该目录运行编辑器。

编辑器根据自身可执行文件的位置读取游戏数据；只会在用户执行相应操作时更新库存、配置或编辑器数据。它不会修改游戏可执行文件，也不需要管理员权限。编辑前请备份重要文件，并避免游戏和编辑器同时修改同一文件。

更多内容请参阅[便携版打包说明](docs/PACKAGING.md)。

## 功能

- 浏览、搜索和编辑库存物品，包括物品定义、稀有度、品质、自定义名称和属性。
- 使用武器、武器箱和音乐盒模板创建物品。
- 管理储物单元内容，并校验账户和容量。
- 连接此 fork 的 Source RCON 服务，列出、查找、检查、添加、移除并保存物品。
- 编辑界面支持的 `config.txt` 字段，同时保留编辑器未建模的库存和配置数据。
- 支持英语和简体中文界面、浅色/深色/跟随系统主题，以及可选的在线游戏数据更新。
- 使用基于文件快照校验的原子保存，降低覆盖其他进程修改的风险。

## 支持平台

提供以下平台的便携构建：

- Windows x64
- macOS Intel（x86-64）
- macOS Apple Silicon（ARM64）
- Linux x64（基于 glibc，并需要 X11 或 Wayland 桌面会话）

界面使用 CPU 渲染，不依赖 DirectX、Metal 或 Vulkan 等特定 GPU API。macOS 构建未签名，系统可能会要求用户确认后才能打开下载的应用。

## 构建与测试

安装 stable Rust 工具链及[便携版打包说明](docs/PACKAGING.md)中列出的平台依赖，然后在仓库根目录运行：

```bash
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

可使用 `scripts/package.py` 为当前平台生成 release 包。Windows 示例和 CI 构建矩阵见打包说明。

## 许可证

本项目采用 [MIT 许可证](LICENSE)。随包提供的字体采用 [OFL-1.1](https://github.com/SpaceTimee/Fusion-JetBrainsMapleMono/blob/main/OFL.txt) 许可证；许可证说明包含在每个便携包中。

## 贡献

欢迎在本仓库提交 issue 或 pull request。

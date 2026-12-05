[English](README.md)

# CSGO GC 编辑器

这是一款便携桌面编辑器，适用于 GT-610 的 CS:GO GC fork。构建目标包括 Windows x64、Intel 与 Apple Silicon macOS，以及 Linux x64。界面使用 iced 和 tiny-skia，由 CPU 渲染。[GC fork](https://github.com/GT-610/csgo-gc)

## 使用

1. 将对应系统的 ZIP 解压到游戏目录，程序应与 `csgo/`、`csgo_gc/` 同级。
2. 离线编辑前先关闭游戏，并备份库存和配置。
3. 从游戏目录启动编辑器。如需操作正在运行的 GC，请在 RCON 页连接。

## 功能

- 搜索并编辑库存，支持改名、皮肤、印花、涂鸦和其他物品属性。
- 按模板创建武器、武器箱、钥匙和音乐盒。
- 查看存储单元内容，并在离线库存中存入或取出物品。
- 编辑 GC 配置和玩家战绩。库存读取不完整时只读，离线保存前检查磁盘文件是否已变化。
- 通过 RCON 查询、查看、给予、移除物品，或保存实时库存。
- 支持简体中文、英语和可选的在线物品数据。

## 构建

运行 `cargo build --locked` 构建开发版本，或运行 `cargo build --locked --release` 构建优化版本。将构建产物放进游戏目录启动。完整打包命令和平台要求见 [便携打包说明](docs/PACKAGING.md)。

## 许可证

应用采用 [MIT 许可证](LICENSE)。内嵌字体从 [Fusion-JetBrainsMapleMono](https://github.com/SpaceTimee/Fusion-JetBrainsMapleMono) 裁剪，遵循 [SIL Open Font License 1.1](assets/OFL.txt)。

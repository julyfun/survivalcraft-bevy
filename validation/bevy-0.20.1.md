# Bevy 0.20.1 升级与开发编译加速

日期：2026-11-25。目标是从 Bevy 0.16.1 升级到[官方最新稳定版 0.20.1](https://github.com/bevyengine/bevy/releases/tag/v0.20.1)，并按用户要求采用 Bevy 推荐的开发编译加速方案。

## 配置与迁移

- `Cargo.toml` / `Cargo.lock` 精确锁定 Bevy 0.20.1；按新版功能集合启用 3D、UI、窗口、键鼠、GLTF、音频与 UI picking。
- Bevy 0.20.1 要求 Rust 1.97.1。已安装该工具链，项目通过 `rust-toolchain.toml` 选择它，保留用户全局默认工具链。
- 将网格导入迁到 `bevy::mesh`，全局环境光迁到 `GlobalAmbientLight`，光标设置迁到独立 `CursorOptions` 组件，关闭存档消息迁到 `MessageReader`。
- GLTF 场景根迁到 `WorldAssetRoot`，保留原有 `#Scene0` 标签。新版 GLTF 默认不转换坐标，与现有导入资源保持一致。
- 字号迁到 `FontSize::Px`，文本对齐使用 `TextLayout::justify`，边框使用四边颜色 API。
- 菜单和合成按钮采用 `ui_widgets::Button`、`ActivateOnPress` 和 `On<Activate>` 观察器；悬停颜色使用 `Hovered`。移除旧 `Interaction` 轮询路径。
- 云纹理使用新版资产加载 builder；材质更新适配 `AssetMut`。
- 运行检查发现新版 `ImageNode::Auto` 保持纹理比例，导致菜单背景只覆盖中间正方形。背景已显式改为 `NodeImageMode::Stretch`；相机关闭与 `Tonemapping::None` 不相容的默认色带抖动。两处修正均通过最终编译与回归测试，视觉重验因用户中止桌面控制而未完成。
- Windows 的 wgpu-hal 与 gpu-allocator 曾分别解析到 windows 0.62/0.58，产生 DX12 类型冲突。已在锁文件统一到 windows 0.62.2，无需修改第三方源码。重建锁文件后如再次出现此冲突，执行 `cargo update -p windows@0.58.0 --precise 0.62.2` 后重新验证。

## 开发与发布命令

```powershell
cargo dev -- --seed 9217 --play
cargo dev -- --creative --flat --seed 42 --play
cargo build-dev
cargo test-dev -- --include-ignored
cargo dev -- --verify-terrain --through-pass 3
# 发布时不启用 dev feature，Bevy 静态链接。
cargo build --release --locked
```

`.cargo/config.toml` 中的开发别名使用 `target/dev` 和 `--features dev`。该 feature 启用 Bevy 动态链接；开发 profile 开启增量编译、项目优化等级 1、依赖优化等级 3、行号调试信息，Windows 使用 Rust 工具链自带的 `rust-lld.exe`。配置参照[Bevy 官方快速编译说明](https://bevy.org/learn/quick-start/getting-started/setup/#enable-fast-compiles-optional)。首次构建仍需编译整个引擎；源代码修改后仍需重新编译并启动。

动态链接程序请通过 `cargo dev` 启动，以便 Cargo 设置 DLL 搜索路径。发布构建不依赖 Bevy 开发 DLL。旧 `target/debug` 程序和 `build/` 下的压缩包可能仍使用 0.16.1，不计为本次升级的交付程序。

## 验收

| 检查 | 结果 |
| --- | --- |
| Bevy 0.20.1 动态开发配置 `cargo check --locked --features dev --target-dir target/dev` | 通过，无编译警告 |
| 不启用 dev feature 的静态配置 `cargo check --locked --no-default-features --target-dir target/dev` | 最终代码通过，无编译警告；未构建发布优化程序或重新打包 |
| `cargo fmt --all -- --check` | 通过 |
| 原版 288 份快照及笔刷核 SHA-256 | 通过 |
| `cargo test-dev -- --include-ignored` | 最终代码六项通过：216 份地形样本逐字段匹配，72 个区块正反加载一致，原有配方、噪声、RGN/RLE 与编辑/射线回归保留 |
| 动态开发程序构建及缓存复用 | 引擎首次优化构建约 7 分 40 秒；随后构建项目程序 8.21 秒；无修改再次构建 Cargo 报告 0.41 秒、实测墙钟约 0.56 秒。最终 UI 修正后的测试目标重编译 1.71 秒。缓存命中耗时不等同于真实代码修改后的重编译耗时 |
| 地形前三遍对照 | 退出 0；包含第四遍的全部 288 份诊断结果与升级前 JSON 完全一致，已知第四遍差异未扩大 |
| Windows 大陆启动与菜单出图 | 已观察到标题和菜单版本 0.20.1、3D 地形、天空、模型、文字与菜单；适配器为 RTX 4070 SUPER、NVIDIA 617.42、Vulkan |
| Windows 平坦入口、按钮交互与背景修正后的视觉重验 | 用户按物理 Esc 中止 Computer Use，已停止一切桌面操作。这些项目未完成，不能记为通过 |

本轮图形启动命令为 `cargo dev -- --seed 9217 --save-dir target/bevy20-playtest-saves`。存档与常用用户存档隔离。保留升级后的窗口供用户继续操作；最后两处 UI/相机修正需关闭当前窗口后再次执行 `cargo dev` 才会进入运行程序。

完整新版本诊断见 [terrain24-report-bevy20.json](terrain24-report-bevy20.json)。启动日志仍包含本机原有 Vulkan SDK 图层 JSON 路径缺失信息，但使用实际 Vulkan 适配器成功出图；未修改系统设置。

本次不改地形、规则与存档格式。第四遍的已知树木等差异、服务器权威联机和增强光影继续按主计划推进。Linux 和移动平台尚未在此次引擎升级后重新实测。

## 后续补验（2026-11-25）

上面的中止记录保留升级当时的状态。用户继续开发后，已完成新版菜单背景、帮助/设置、平坦创造、快捷栏、背包、暂停/恢复和大陆生存入口的实测，并修复按钮隐藏后的重复点击失效；默认大陆四遍已达到 624/624 份原版快照完全匹配。详见[第四遍与图形补验记录](pass4-2026-11-25.md)。

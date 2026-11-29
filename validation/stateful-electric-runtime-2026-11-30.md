# 计数器、锁存器与电路记忆验收

基线提交为 `87a1a47672f8404f0feccf238d1456089aa285a7`；本批继续优先机制。正式玩法接入计数器 184、SR 锁存器 146、按连接面输出以及持久电压。单人/本地/TCP 都使用 ServerApp/Core。协议仍为 38，最大存档格式为 8，未启用记忆的旧世界保持原有格式。

## 原版证据

- 执行未修改的 Survivalcraft.exe `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71` 与 Engine.dll `785a029edade565db29ad1aa6044cdb04674943c4dfdbf437d7ab2c0e7919fcc`。
- REA 6.8.0 实际源检查 86 个方法体，coverage 完整且无截断。记录位于 `stateful-electric-rea-evidence.json`，没有用 IL 静态检查冒充运行验收。
- 原版 18,432 个端口、300 次放置、52 次旋转、48 姿态 / 1,152 顶点 / 1,152 射线一致；模型来自原版 Gates。
- 240 条 / 30,720 帧有序声明连接、构造器、触发优先级、时钟与浮点位、原版实际 Save/Load 构造后输出一致。重复连接和被排除连接单独声明，不视为正常拓扑性能测试。
- 24 条 / 4,320 帧完整原版 SubsystemElectricity.Update 线路，逐帧比对分端输出、节点/连接、实际求值次数、累计时钟、地形及持久电压。包括低/高时钟、导线拆接、器件旋转、生成与修改最后通知覆盖。
- 七组原版 Save/Load 查询验证删除槽 LIFO 复用、重复加载、负零与实际 501 条保存上限。生产几何包不含期望轨迹。
- `target/stateful-electric-reference-final2` 与 `...repeat2` 两次独立原始导出字节一致，SHA-256 `542de76500d3d300a41df7923f427f9fe6fb2650e7fc37159ec5c2167331f7fa`。原程序集在宿主 CLR 上运行，未声称与原 UWP CLR 的非确定性全局调用顺序完全相同。

## 正式服务器与存档

四组生存/创造 × 本地/TCP 普通输入场景覆盖计数、上溢负零、下溢、恢复、锁存器时钟采样/保持/反转；每组真正销毁 Runtime、从实际保存重开、恢复两个 peer，再按按钮。库存不变；稳定后新增求值为零。八组普通挖掘、放置、四方向旋转、支撑拆除与新掉落验收通过，重放置从空状态开始。

Core 专项覆盖格式 2～8 兼容、显式空记忆、损坏字段/电压拒绝、原版子系统作用域、旧覆盖存档移除原版记忆、世界列表与模式转换、Adventure 基线、区块卸载清空图但保留记忆及实际回载。全量 259 项零失败/零忽略，包括既有 1 米跳跃、背包/合成、战斗及联机回归；严格 Clippy 已通过。

首轮唯一失败是验收场景把减数按钮置于生存 5 米距离之外。场景压紧后全部通过，正式距离/射线校验未修改。另一个 Clippy 风格问题已按等价 match 分支修正。

独立服务进程在两种模式各执行初启/重启，共四个进程；每次使用两个普通 TCP 客户端，两模式各 14 个观测状态均通过。新观察者会在正常出生点附近挡住操作射线，因此探针通过普通 Input 行走将其移开，并等输入对应快照确认；没有放宽身体遮挡、距离或直接写位置。首两版探针的失败日志保留在 target 的 v1/v2 目录，最终为 v3。

四组原生窗口（生存/创造、英语 DPI 1 / 简中 DPI 2）共 68 状态 / 68 图 / 68 次 Save 确认后的后续快照，全部通过。输入走正常桌面鼠标与运动适配器，只读相机/地形/库存；库存保持、计数与溢出分端、锁存器时钟/保持/反转及旋转清空两器件记忆均通过。人工查看了溢出和锁存器亮灯截图，确认模型与灯的可见反馈。该图像检查不等同于 framebuffer 一比一。Vulkan loader 留有本机缺失可选 layer manifest 的旧环境警告，四次均正常绘制、保存图像并以成功状态退出。

正式预览 `target/dev/debug/survivalcraft-bevy-stateful-electric-preview-v1.exe` 摘要为 `c31655eeded154fe74a40bbf830b85e4dfbfc9c9b327c4de45a6593f42edd9c0`。七组不安全课程组合均在写目录前拒绝。3,059 份既有 src/data、夹具与验证证据按基线提交后工作区原始字节核对；18 份测试重写报告归档 target/stateful-electric-regenerated-baseline 后恢复，不改变历史 CRLF。此前五份玩法预览别名保持。用户普通 9217 存档 SHA-256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。

本批审计见 `stateful-electric-runtime-audit.json`，保护恢复清单见 `stateful-electric-baseline-preservation.json`。Bevy 0.20.1、Rust 1.97.1、动态链接/增量/dependency opt3/rust-lld 配置保持；用户临时 CPU 预算已按期限解除。

## 复现与范围

```powershell
node tools/inspect_stateful_electric_reference.mjs
pwsh -NoProfile -File tools/export_stateful_electric_reference.ps1 -OutputDirectory target/new-stateful-source
python tools/pack_stateful_electric_reference.py --reference target/new-stateful-source/reference.json --output target/new-stateful-shapes.json.gz
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo dev -- --stateful-electric-course --save-dir target/new-stateful-play
```

规则与原版边界见 [机制文档](../docs/stateful-electric.zh-CN.md)。普通更改/旋转清除该格电压，邻线修改/区块卸载保留；原版负零重启后丢失上溢指示和 Save 只保存 501 条均保留。没有新增任意状态写入 RPC；规范化窗口回放不声称物理输入。原版源目录和用户普通存档只读。

本批不宣称完整电路或画面/声音一比一。LED、转换/传感器、随机与其他存储器、活动部件和复杂编辑器仍待扩展；素材、音画精修、体素光传播和移动触控继续后移。整体游戏目标仍在进行。

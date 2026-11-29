# 权威睡眠接入（2026-11-29）

本阶段将既有原版 2.4.40.8 睡眠源执行模型接入正式玩法。C 身体面板的睡眠按钮提交逻辑 `Sleep`；服务端按实际身体、地面、湿度、疲劳和九条地形射线裁定资格。客户端接收只读状态及稳定原因码，用 Fluent 呈现中英文提示。键盘/鼠标唤醒转成 `WakeUp`，原版严格大于十秒及主动/昏睡区别仍由服务器校验。没有移动端界面或触控实现。

## 架构与持久化

共享 Core 负责疲劳消耗、随机短暂黑屏、强制昏睡、睡眠恢复、受击/失血/变湿/白昼唤醒、统计和个人复活点。睡眠期间阻止库存/投掷/交互与移动/视角命令；关闭原有容器，保留正常保存、容量同步和死亡复活通路。单人本地 ServerApp 与真实 TCP 使用相同代码，没有客户端改血量、疲劳或时间的路径。

网络 tick 仍是 30 Hz。每次实际模拟使用共享动态步长；全体已连接的活玩家完全入睡后采用原版每帧二十次、每次 0.05 秒的策略，熔炉、篝火、身体、生理、天气、流体与动物规则一起推进。一次外层帧才执行一次的雷电展示状态与实际时钟维持分开。唤醒或新加入醒着的玩家使策略恢复。至少一个活玩家入睡才允许加速，死亡不替代这个条件。

协议升级到 **33**。保存实际睡眠/疲劳/统计/个人出生点的世界使用 **格式 7**，仍接受旧 2..6；未产生新状态的世界/冒险快照保留原格式。只保存原版持久字段，读档重新建立渐隐、瞬态消息/计时器和最小湿度。属性编辑、世界列表和 Adventure 恢复也认识新版本。新状态不被旧读者静默丢弃。

个人复活点取实际醒来位置加 0.1 米；复活采用源模型 17³ 候选搜索和严格评分比较，清除新身体的疲劳瞬态，保留玩家统计及个人出生点。

## 原版依据

继续使用上一阶段冻结的 24 条 / 25,100 帧、43 组真实地形资格、1,024 个方块舒适度、12 个严格边界、10 组时间策略、6 组出生搜索与 322 个完整 REA 方法锚点。历史夹具没有因接入而改写。

新补 Pericles18/32 原始字体，分别从真实原版 FontReader / GetGlyph / MeasureText / FontBatch2D.QueueText 导出 190 个 ASCII 字符和 48 组队列，包含 2,928 个顶点；两次独立 D3D11 WARP 导出完全一致，Bevy 字体几何比较最大误差 0。新增数据独立存放，旧 12/24 字体表原字节保留。检查脚本为 `tools/import_sleep_fonts.py --check`。

## 验收与证据

全量 177 项通过，零失败、零忽略；包括新增 Unicode 淡入节点保持测试、一米高格跳跃和原版地形。严格 Clippy 全目标、格式检查通过。历史测试报告重新生成的副本保存在 `target/sleep-runtime-regression-reports-final`，既有历史证据原字节保留。真实专用进程和普通 TCP 验收使用 `tools/verify_sleep_server.py`；窗口验收使用 `tools/verify_sleep_native.py`，课程只在 Runtime 之前准备，之后由普通逻辑命令及键盘状态/窗口事件操作。

窗口验收修复了首次黑屏时的遮罩管线延迟，并检查实际地面、图标和人物预览后再截图；渐暗图必须比正常图更暗，黑屏分别验证浮动文字、底部提示像素和提示居中。Unicode 淡入复用已有文字节点，避免每帧重建导致文字从未完成布局；英文和中文都在原生渲染中复核。

最终同一私有二进制完成六组 / 二十张 1180×720 截图，并逐张人工复核；全部通过普通输入窗口事件驱动。手动入睡/淡出/提前醒来各五图，露天拒睡各三图，强制昏睡/自动醒来各两图。每组随后检查真正保存的疲劳、睡眠统计、个人出生点与格式 7，没有直接修改运行中的 Core、Session、库存或相机。详细哈希与状态在各组 JSON 中。

| 场景 | 语言 | 图像与保存检查 |
|---|---|---|
| manual | en-US | [awake](sleep-manual-en-US-awake-1795915133090305300.png) / [body](sleep-manual-en-US-body-1795915134742815300.png) / [falling-asleep](sleep-manual-en-US-falling-asleep-1795915136573539600.png) / [asleep](sleep-manual-en-US-asleep-1795915138258068200.png) / [awake-again](sleep-manual-en-US-awake-again-1795915139293438300.png) |
| manual | zh-CN | [awake](sleep-manual-zh-CN-awake-1795915116386332700.png) / [body](sleep-manual-zh-CN-body-1795915118130679300.png) / [falling-asleep](sleep-manual-zh-CN-falling-asleep-1795915119937593800.png) / [asleep](sleep-manual-zh-CN-asleep-1795915121636747900.png) / [awake-again](sleep-manual-zh-CN-awake-again-1795915122674920600.png) |
| open | en-US | [awake](sleep-open-en-US-awake-1795915091080316900.png) / [body](sleep-open-en-US-body-1795915092736432800.png) / [no-shelter](sleep-open-en-US-no-shelter-1795915093231888300.png) |
| open | zh-CN | [awake](sleep-open-zh-CN-awake-1795915103353385800.png) / [body](sleep-open-zh-CN-body-1795915105003264800.png) / [no-shelter](sleep-open-zh-CN-no-shelter-1795915105490588400.png) |
| forced | en-US | [unconscious](sleep-forced-en-US-unconscious-1795915144620027000.png) / [recovered](sleep-forced-en-US-recovered-1795915151350761700.png) |
| forced | zh-CN | [unconscious](sleep-forced-zh-CN-unconscious-1795915158700606700.png) / [recovered](sleep-forced-zh-CN-recovered-1795915163225448200.png) |

真实专用服务器三次启动分别完成手动场景创建、睡眠中恢复与强制昏睡。两个普通 TCP 客户端验证醒着的观察者阻止加速；20 个网络 tick 推进约 0.666667 秒，观察者断开后 8 tick 推进约 8 秒。库存/移动锁定、手动提前醒来、强制昏睡禁止手动醒来、白昼自动醒来、熔炉推进和个人出生点保存均通过。执行实际旧格式 6 读者拒绝新档，确认文件哈希不变；重复服务器无法抢占租约。见 [TCP 报告](sleep-server.json)。

[架构/历史数据/普通存档审计](sleep-runtime-architecture.json)确认原有 1,018 份夹具/数据与 Cargo 加速设置不变。普通存档 SHA256 为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`，本阶段只使用 `target` 下的新私有世界。

复现入口：`cargo test-dev -- --include-ignored --test-threads=1`；严格 Clippy 使用 `--locked --features dev --target-dir target/dev --all-targets -- -D warnings`。`--sleep-course manual|forced|open` 与 `--capture-sleep-ui KIND` 要求新的私有保存目录。窗口脚本依次运行六组；真实进程脚本另需保留的旧读者可执行文件。`tools/check_sleep_runtime.py` 检查本机验收产物与旧数据，原版字体独立导出使用 `pwsh -File tools/export_sleep_font_reference.ps1 -OutputDirectory target/sleep-font-reference`，再用另一目录重采。

## 明确边界

这是中央权威服务端对原版规则的整合，并非执行原版整个 UpdateScheduler 或复用它的世界文件层。Default 更新顺序采用既有源探针的稳定 VitalStats→Sleep 次序；全员菜单/失去活动输入继续沿用本项目已有的即时暂停适配，网络保活与死亡界面计时维持外层 tick。帧时钟与世界时间分离。

本阶段没有复现卧倒人物/睡眠相机动画、完整 VitalStats 面板、分屏/VR，以及原版 World.xml 玩家睡眠字段导入；不声称原版全帧像素一致。窗口回放通过适配器写普通输入事件，没有物理鼠标键盘、焦点抢占或光标接管的主张。身体/物品采用现有 Bevy 渲染及已移植资产。呕吐粒子、完整库存/HUD 剩余操作与高效基础电路仍需继续推进。

# 世界菜单的源执行门禁（正式界面接入前）

本阶段固定原版新建/修改世界的实际表单规则，协议仍为 32。`world_browser.rs` 和对应对照模块仅在 cfg(test) 编译；正式 Play、世界列表、加载和界面尚未替换，不将本门禁计作世界管理完成。前一正式进食提交为 `2596d46`。

直接执行未修改的 NewWorldScreen / ModifyWorldScreen 构造、文本框 setter 和原始 TextChanged 回调、Update / Enter、模式允许列表、WorldSettings.Save / ResetOptionsForNonCreativeMode，以及真实递归字典比较。包含 260 组新建和 180 组修改界面帧、64 次随机默认世界名 Enter、两次从 Options/主菜单返回、十二次起始位置按钮、四十八次设置重置、二十七次独立字段修改、五次 Setup Players 分支前缀。Rust 对照零差异，夹具独立重采两次与最终版本逐字节一致。

探针使用真实离屏 D3D11 WARP、原版字体/图集及 packed XML/样式读取器，没有显示窗口或发送 OS 输入。焦点、上一屏幕、Random seed 42 和已处理的逻辑点击标志为显式上下文；不声称物理键鼠或原版整屏像素一致。开始设置文本之前先执行初始帧，避免把“尚未填入默认名称的空框”误当成玩家清空名称的操作。版本/内容读取器的 WinRT 元数据不能在 .NET Core 中完整枚举，改用 Windows PowerShell 5.1 / .NET Framework 后可直接运行原方法；未修改 DLL、方法或类型枚举实现。

已确认的细节：

- 新建模式顺序是 Creative、Survival、Challenging、Harmless、Cruel；修改列表另含 Adventure。残酷世界不能再改变模式，仍可有效重命名。
- 名称和种子框按十四个 UTF-16 单元截断，可能截断代理对。夹具用原始单元数组记录，不替换为其他字符；源名称仍按 ASCII 字母/数字/空格及边界规则校验。Rust 表单保留原始单元，序列化非法 Unicode 时明确拒绝，避免保存另一个种子；该 JSON 边界不声称是原版序列化执行。
- 空种子提示仅在种子为空且未聚焦时显示。无效名称隐藏 Setup Players 并显示错误；修改界面 Apply 需要有效且已变化，Upload 需要有效且未变化。
- 从世界选项返回保留当前草稿与 RNG；从主菜单进入创建新的默认设置和随机名称。起始位置按 Easy / Medium / Hard 循环，使用原版 1,487 个候选名称及真实随机流。
- 完整设置 Save 有二十七个键，live-only Save 有十五个；种子、起始位置和地形生成参数不参与修改界面的脏值比较。材质包、调色板和原始序列化版本参与比较，不能只比较名称/模式。
- 非创造模式重置把 FlatContinent/FlatIsland 变回 Continent/Island，恢复 Living、Changing、天气和冒险机制、地面高度/粗糙度/方块；保留其余源字段。修改已有世界时还会恢复原有季节选项。不能把所有设置都恢复默认值，也不能只改变模式字段。

五次真实 Setup Players 点击会执行上述重置并进入 WorldsManager.CreateWorld，但探针没有 UWP 程序包标识，在创建私有目录时收到 HRESULT `0x80073D54`。原版存储根只指向解析验证过的 workspace/target 内路径，没有创建目录或写世界文件；finally 恢复原根。此证据仅支持分支前缀，不能证明原版世界创建、存档往返或种子转换执行。REA 原始 CIL 中可读到字符串种子按 UTF-16 加权求和、`"0"` 特例与空种子时钟分支；正式接入时不能把文本种子直接当现有 CLI 的 u32 种子。文件层仍需独立验收。

REA 未修改，游戏及 Engine.Storage 共 193 个方法锚点完整，无截断。`tools/check_world_browser_reference.py` 检查夹具/独立重复导出、实际调用数量、源码边界和历史证据。目标测试 1 passed、0 failed、0 ignored、153 filtered；严格 Clippy 通过。本阶段没有重复全量 154 项测试，也没有生成新的正式游戏可执行文件。原有协议、Core、Runtime/Wire、客户端、保存、菜单、世界规则、Cargo 加速配置和旧夹具保持不变。

普通存档只读 SHA256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`，年龄和 156 条编辑保留。移动 UI/触控依旧是远期安排。下一步将此纯设置/表单模型接入单一窗口中的世界生命周期：真正列出已有世界、异步启动本地权威 server、加载前校验文件与锁、退出时保存并停止旧 host、清理旧 replica/渲染瞬态，以及创建和修改模式时的库存族与冒险快照。需要用真实创建/选择/读取/返回路径、本地/双 TCP 与原生窗口分别验证，不能用显示一个列表或改客户端布尔值替代。

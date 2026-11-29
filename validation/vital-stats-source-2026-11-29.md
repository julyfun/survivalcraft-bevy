# 身体/生理面板源执行门禁（2026-11-29）

当前是接入前的原版证据与纯模型阶段，**尚未把 VitalStats 面板、自损意图或倍率/帮助弹窗接入正式玩法**。正式睡眠仍以 `cc9c30a` 为基线，协议 33、存档格式 7 和 Cargo 加速不变。新领域模块均为 `cfg(test)`，不在客户端改服务器数值。

## 执行与零差异对照

使用原版 2.4.40.8 DLL 和真实离屏 D3D11 WARP 设备运行 VitalStatsWidget 构造、Update、Measure/Arrange。先完成 CPU 依赖设置，再用原始字体和图集替换旧探针占位内容；内容读取器显式登记，避开 UWP 程序集类型发现。原方法没有打补丁。

- 720 组稳定组件上下文：六模式、男女、等级边界、体力和疾病组合；核对七个量条投影、标题、五个数值标签以及四类倍率的完整有序列表。等级倍率饱和与标签原始等级分开。
- 41 组服装列表：全部单件、空列表和两套有序组合，检查真实速度倍率明细、衣物项过滤及保温数值文本。速度把衣物组先相乘，再乘入总倍率；直接折叠屏幕各行会改变浮点舍入。
- 72 次实际 ChokeButton 更新：原 Health.Injure 处理固定 0.1 伤害、忽略无敌、覆盖死者/临界生命及全部模式。Rust 对照生命与死因为零差异。原版也记录了损血统计和死亡条目，但本门禁**不宣称完整 PlayerStats 已移植**。
- 413 次原 ValueBarWidget.Draw：七种量条样式，在每个半格阈值前一浮点、阈值及后一浮点采样；33,040 个顶点的位置、UV、RGBA 和索引零差异。模型目前针对生理面板的水平、不混色、半格样式，不能当作所有 ValueBar 模式完成。
- 十二种链接各执行 OK/Cancel 两条真实关闭路径，共 24 次原 VitalStatsWidget.Update → 原弹窗构造 → 原关闭。八组倍率弹窗的有序名称、值和总数文本另由 Rust 对照。主面板实际布局与弹窗大小随夹具保留。

格式对照发现原版单精度自定义数字格式与 Rust 固定格式不同：`12.5%` 原版显示 `13%`；某个等价 `f32` 倍率 Rust 直格式化为 `2.17`，原版是 `2.18`。验证适配器先使用七位有效十进制数，再以十进制整数位实施中点远离零舍入，保留原有零容差，没有放宽验证。该格式化目前仅在源对照中，正式 UI 接入时需提取为客户端工具。

REA 的 353 个方法锚点均完整、无截断。独立两次导出的 JSON、gzip 和 manifest 原字节相同；解压 SHA256 为 `40dbf4e0b7d7f871cdc0da2da4206f1f05b14339eaa19d7716e58319576ba599`。原 DLL、XML、字体和图集定义哈希均纳入检查。

## 帮助页的边界

原 HelpScreen 构造触发 VersionsManager 静态初始化，其 `assembly.DefinedTypes` 枚举遇到不支持的 UWP 平台类型并失败；[实际异常链](vital-stats-help-constructor.json)已单独重跑留档。这里只按检查过的静态 CIL 从 Help.xml 构造显式字典，再运行未改动 GetTopic 和实际链接/MessageDialog 分支。八主题文本被保留，但**不声称帮助构造、平台过滤或文本规范化算法已独立执行**。Dispatcher 使用其真实 Initialize；父 Gui 为显式 Canvas/WidgetInput(None) 上下文，不是物理键鼠或原版整帧验收。

原 Widget.Update 之前的 ComponentLevel 属性来自实际 Calculate*Factor 调用；这是稳定组件快照对照，不覆盖完整原版调度顺序、完整渲染器或 Bevy 原生 UI。当前没有新的窗口截图或联机功能完成主张。

## 验证

全量 **180 项通过，零失败、零忽略**（显式执行资产测试）；严格 Clippy 全目标和格式检查通过。新源对照报告分别为 [面板/倍率](vital-stats-widget-source-report.json)、[量条](vital-stats-bar-source-report.json)、[自损](vital-stats-choke-source-report.json)。[架构与源证据审计](vital-stats-source-architecture.json)确认历史 1,023 份夹具/数据不变，正式服务端/客户端/协议/存储没有变化，普通存档哈希保持。

复现：`pwsh -File tools/export_vital_stats_reference.ps1 -OutputDirectory target/vital-stats-reference`，另用 `target/vital-stats-repeat` 重采；`cargo test-dev vital_stats_parity -- --nocapture`；全量使用 `cargo test-dev -- --include-ignored --test-threads=1`。`tools/check_vital_stats_reference.py` 需要本机导出与验证产物。

## 继续接入的具体要求

1. 原身体面板 VitalStats 图标位于睡眠按钮上方；替换原版 ModalPanel，不在库存上叠一张假面板。标题、七量条及五数值、原版 18u 链接字体和 614×382 布局须接实际只读权威状态。
2. 倍率理由使用 `level_details::Reason` 稳定身份和参数，数值及服装来源留在服务器；客户端负责英文原版格式和 Fluent。不能把英文描述作为服务器/存档身份。
3. 八帮助主题、四倍率明细弹窗及 OK/取消/快捷键关闭都应可用；明确界面弹窗与世界活动输入的暂停语义，验证没有点击穿透、库存拖动或视角输入泄漏。
4. 自损只能提交无金额、无受害者 ID 的逻辑意图，复用同一 Core 伤害、死亡、掉落和复活路径。覆盖创造无敌、残酷/冒险、睡眠拒绝、首帧前连续自损、立即保存/读档和普通双 TCP；不能由客户端扣血或绕过权威规则。
5. 正式接入后做中英实际事件/GPU、量条边界、倍率切换、帮助滚动、真实服务器与保存验收；保持移动 UI/触控远期，仅保留输入、显示、领域和服务端必要解耦。整体复现仍在进行。

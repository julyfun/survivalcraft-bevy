# 睡眠、疲劳和时间策略的源执行门禁

这是提交 `7042b78` 的历史源执行阶段。正式玩法接入和当前边界见[睡眠运行时验收](sleep-runtime-2026-11-29.md)；旧架构审计脚本仅用于该历史阶段。

本阶段为正式睡眠接入准备可重复的原版证据和设备无关领域模型。`sleep`、`player_spawn`、`sleep_parity` 当前只在 cfg(test) 编译；没有给当前游戏增加睡眠按钮、疲劳字段或睡眠命令。唯一正式运行时变化是修正通用火把碰撞/射线盒，协议仍为 32。此前世界属性与独立背包阶段的功能保持，整个复现目标继续进行。

`tools/export_sleep_reference.ps1` 执行未修改的 Survivalcraft 2.4.40.8 程序集。实际调用 Sleep 的 CanSleep/Sleep/WakeUp/Update/Load/Save、VitalStats.UpdateSleep、SubsystemTime.NextFrame，以及 PlayerData.FindNoIntroSpawnPosition。提供明确的身体、生命/受伤、湿度、时钟、逻辑输入和对话框依赖；地形射线、提示、音频队列、随机流、延迟委托和统计是原版实际结果。没有改方法体，也没有把源文件、UI/GPU、声音设备或完整原版调度器称为执行通过。

原版 UpdateOrder.Default 依对象哈希排序；本门禁固定 VitalStats.UpdateSleep 后 Sleep.Update，公开此顺序。Attacked 场景调用 Sleep.Load 安装的实际委托；没有安装 VitalStats.Load 的独立十秒抑制委托，后者单独给定初始攻击时刻。死者场景直接执行私有 UpdateSleep，不代表完整 VitalStats.Update 会更新死者。领域模型保留这些显式边界，正式接入需另核对服务器各阶段顺序和攻击事件。

证据与比较范围：

- **24 条/25,100 帧**：疲劳消耗、阈值提示、呻吟冷却、随机黑屏、强制昏睡、手动唤醒与对话框、自动白天唤醒、固定夜间、创造模式/机制关闭、受潮/受伤/被攻击唤醒、死亡、重复入睡、显式唤醒、加速 dt 与帧时钟分离。标量按 f32 位比较，随机流、统计、生成点、输入清除、提示、延迟队列一致；九条实际提示和九次实际呻吟入队匹配。
- **43 组适睡条件**及 **1,024 个实际 SleepSuitability 字段**：干地、地面舒适性、疲劳/湿度严格门槛、九个独立屋顶孔和不同形状的屋顶。Rust 通过现有真实地形 segment query 重放，不使用固定“有屋顶”替代。
- **12 个严格时界**：5/10/180 秒及其刚超过值。手动十秒、强制昏睡五秒与自动最短一百八十秒均保留严格不等号。
- **10 组 NextFrame 策略**：醒着、全睡、一睡一醒、一睡一死、全死、菜单暂停和无人；当前帧先采用旧策略算 dt，再决定下一次 fixed=0.05、UpdatesPerFrame=20。不能只跳时间或只恢复疲劳。
- **6 组重生搜索**：平地、堵塞、低顶、透明地面、无地面及其他玩家重生点避让；原版 17³ 搜索顺序、分数和严格取更优规则得到相同最终位置。
- **5 种火把碰撞盒/270 条射线**：实际 Torch.Initialize 以原模型 CPU 数据构建，实际 GetCustomCollisionBoxes/Raycast 输出。领域适睡测试暴露旧火把仍用整格查询，现已修正 `shapes::boxes` 的通用路径。它影响正常射线/碰撞查询，没有仅对睡眠特判；渲染模型、火把摆放方向及光照不在此修复范围。

睡眠模型的结果使用稳定 Notice/Message 枚举，英文原句映射只在源对照适配器中；没有 Fluent、窗口、键码、鼠标或 GPU 依赖。保存字段与瞬态重建按原版区分：Sleep 只保存起始时刻和是否允许手动唤醒；加载中睡眠恢复 factor=1、minWetness=MAX，并清空消息/延迟状态。WakeUp 将身体位置加 Y=0.1 作为个人重生点。具体名称和 UI 文案将在客户端 Fluent 接入。

两次独立导出 JSON、gzip 和 manifest 逐字节相同。夹具压缩文件和 manifest 位于 `tests/fixtures/sleep24`；解压内容 SHA256 `9f8883169532aedcc845120e951cddab009209ba57bd05c6aad7aaec839d63ab`，实际以 manifest 与检查脚本为准。程序集和输入资源哈希在夹具内。REA 原样检查游戏/引擎的 **322 个方法**，无截断、缺失或不完整覆盖，见 [REA 证据](sleep-rea-evidence.json)。

五项新增门禁通过；全量默认 **141 passed、30 ignored**，随后明确执行全部忽略的资产项 **30 passed、0 ignored**，合计 **171 个唯一测试全通过，无未执行项**。包含已有一米跳跃、地形、联机、存档、背包/合成和世界属性。严格 all-target Clippy 通过；使用项目 test-dev 别名和缓存的动态链接开发目录。日志位于 `target/sleep-parity-tests.log`、`target/sleep-full-tests.log`、`target/sleep-ignored-tests.log`、`target/sleep-clippy.log`。旧阶段报告的本轮生成版本归档到 target，仓库历史报告保留。

`tools/check_sleep_reference.py` 固定 1,014 份历史夹具/数据、Cargo 开发加速、协议/Wire、服务端、客户端和玩法入口未改，仅允许 main 的模块声明及通用火把查询变更。[架构报告](sleep-source-architecture.json)、[组件重放报告](sleep-component-source-report.json)和[本阶段汇总](sleep-source-summary.json)。普通用户存档 SHA256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。本轮没有原生或独立进程睡眠验收，不借用上阶段截图支持尚未接入的功能。

后续完整接入要求：新增受版本保护的服务器睡眠/唤醒意图与只读状态、权威适睡射线、共享 VitalStats 随机流、疲劳/统计/个人重生点保存与导入；联动进食/疾病和睡眠回血、攻击唤醒、身体输入/库存意图锁定、面板关闭与黑屏/提示；全员入睡时整个世界以源 fixed dt 与子步运行，醒来立即退出加速，不能只推进日历。需要复核现有固定 DT 的每个子系统、连接/暂停/超时和单调网络 tick，避免客户端或桌面帧率决定玩法。之后再做普通 UI 输入、双 TCP、重连/重启和原生截图验收。移动 UI/触控仍为远期。

# 转换器与穿墙导线验收

基线 `ebc7a1ee2e1d99c292e181ee4b22fefb962daf6a`。本批接入正式可游玩的数模/模数转换器与五种穿墙导线，未另建客户端模拟。协议 38、最大存档格式 8 与编译加速配置保持；转换器不新增持久字段。

## 原版执行

固定未修改的 Survivalcraft.exe SHA-256 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`，Engine.dll `785a029edade565db29ad1aa6044cdb04674943c4dfdbf437d7ab2c0e7919fcc`。REA 实际源检查 83 个方法体，覆盖完整、无截断。源方法在宿主 CLR 上执行；没有声称复现原 UWP CLR 的全局非确定性调用顺序。

- 64,512 个端口、7,680 个通面掩码、7,680 个面图集槽位、63 次打包、1,350 次穿墙块视线放置、300 次转换器放置和 52 次旋转零差异。
- 96 条 / 12,288 帧有序输入：重复同端、被排除连接、0.5 门限、数模逐连接累加浮点位（含超过 1）、模数最后连接/无连接保持与构造重置零差异。
- 40 条 / 7,200 帧完整原版 SubsystemElectricity.Update：三轴、五材质、四旋转、16 输入组合、异色导线桥接、导线域拆接、临时保持与重算。逐帧时钟、累计余时、实际求值次数、节点/连接/域面集合、六面输出和地形均一致。
- 两种转换器 48 姿态 / 1,152 顶点 / 1,152 射线一致，纹理坐标与浮点位均核对；生产包只有几何。

源导出 `target/converters-reference-final` 与 `...final-repeat` 原始字节完全相同，SHA-256 `820bd3aef01aace2c46a240b6c4f0f8c9a2b8c411acc86bf2769c7ece7f92ae5`。单节点声明输入不作为调度性能证据；完整队列轨迹只声明地形/电路回调上下文，普通玩家拆支撑另用正式 Core 验收。

## 正式游玩

20 组五材质 × 生存/创造 × 本地/TCP（覆盖四旋转）逐一执行 16 个 Gray 输入组合，再真正保存、销毁 Runtime、重新开档恢复两个 peer，继续切换输入；双方四路灯及库存一致，稳定后新增求值为零。八组转换器正常四向旋转、挖掘、默认掉落、按视线重放置、模式消耗与支撑拆落通过。

另有 15 组三轴/五材质正常视线放置及挖掘，15 组三轴真实供电、保存/Runtime 重启/再次切换、正常挖掉穿墙块后两侧器件均拆落与三件默认掉落通过。合计 58 组权威场景、35 次实际 Runtime 重启。所有直接初值写入止于 Runtime 启动前；之后只发普通生产输入，诊断只读。

全量 267 项零失败/零忽略，包含既有 1 米跳跃、背包/合成、战斗、存档与联机回归；严格 Clippy 通过。两种模式的独立服务进程各完成初启/保存退出/重启，共四个真实进程、每次两个普通 TCP 客户端，各 23 个观测状态均通过。完整 16 个输入组合、穿墙四路结果、方向/库存保存及重启后继续切换均核对；没有点击重放或写入 Core 初值。

四组原生窗口（生存/创造、英语 DPI 1 / 简中 DPI 2）共 **92 状态 / 92 图 / 92 次 Save 后续快照边界**通过。每组包括 16 输入组合、清空/逐路点亮、按普通 W 输入绕墙行走至背面、观察四灯及右键旋转；相机和地形只读，库存始终不变。人工查看背面实图确认四灯、转换器与墙体的可见反馈。行走期间即使区块网格尚在等待也继续读取位置以释放按键，避免回放走过目标；没有写相机或角色位置。

![正常行走到墙背面的四路输出](converters-native-Survival-en-US-dpi1-21.png)

七组不安全课程/加载组合均在写目录前拒绝。预览 `target/dev/debug/survivalcraft-bevy-converters-preview-v1.exe` SHA-256 `6412eb48f3c32f512a691594d893271a52ed3730ff6539af54e844eadda33381`；六份既有命名预览保持。3,153 份既有 src/data、夹具和验证证据按基线提交后的工作区原始字节核对；18 份测试重写报告归档 `target/converters-regenerated-baseline` 后恢复，保留原 CRLF。普通 9217 存档仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。

完整审计为 `converters-runtime-audit.json`，保护恢复清单为 `converters-baseline-preservation.json`。最终格式检查、全量测试与严格 Clippy 均通过；Bevy 0.20.1、Rust 1.97.1、动态链接/增量/dependency opt3/rust-lld 保持，用户临时 CPU 预算已按期限解除。

## 复现与剩余范围

```powershell
node tools/inspect_converters_reference.mjs
pwsh -NoProfile -File tools/export_converters_reference.ps1 -OutputDirectory target/new-converters-source
python tools/pack_converters_reference.py --reference target/new-converters-source/reference.json --output target/new-converters-shapes.json.gz
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo dev -- --converters-course --save-dir target/new-converters-play
```

机制约定见 [转换器与穿墙导线](../docs/converters.zh-CN.md)。位值/电压不保存，输入回载后重建；异色桥接与重复累加遵循原版，没有改为方便测试的简化行为。窗口回放不声称物理键鼠输入，模型/纹理检查不等同于 framebuffer 一比一。仍待 LED、随机/其他存储、传感器、活动部件、复杂编辑器和其他主要玩法；整体游戏持续复现，音画精修和移动触控继续后移。

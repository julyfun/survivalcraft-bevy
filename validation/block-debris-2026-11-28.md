# 普通方块碎屑与权威事件（2026-11-28）

本阶段为协议 **19**。99 项全量测试（含 ignored）、严格 Clippy、35 组权威回归通过。普通破坏、传播冲刷、投射物与自然雷击产生的方块碎屑接入正式客户端；服务器决定是否发出、方块值、颜色/纹理规格、强度和事件编号，客户端只负责短暂粒子与绘制。单人本地 ServerApp 和真实 TCP 仍共用 Core；ClientMessage、Input、Intent 未新增设置入口。

## 原版对照与修复

实际执行原版构造/Simulate 的 25 组、5,000 次更新，比较 15,171 个保存的粒子状态；碰撞反弹、重力、阻尼、dt 上限、累计字节透明度、终止时机及六邻光照均一致。另实际执行 1,360 次虚工厂调用，58,300 个初始粒子状态一致；258 种注册方块的类别和属性取自原版，纹理及数据相关 getter 遍历全部 262,144 种 data 后无损压缩。8 次实际 Draw 的 1,424 个顶点、UV、颜色、索引及预乘混合/深度状态一致。

核对类型继承发现雷击叶块表漏了含羞草 256。现改用原版导出的类别元数据，自动/手动雷击对全部六类树叶共 12 次真实调用与 RNG 对照通过。此前 lightning24 的五类样本保持原数据，文档修正其覆盖范围。

连续液体传播验收发现旧代码把空气也送入掉落流程，消耗 AirBlock 随机数并产生无意义碎屑。原版 DestroyCell 的非空气判断已补齐，另以未改写的实际原版方法验证“空气变成水”不产生碎屑、不消耗掉落 RNG。该参考只证明此 guard，不代替完整流体行为通知验收。

六个导出器独立重采，10 个 JSON/gzip/manifest 文件及属性表逐字节相同。没有修改原版方法、CIL 或替换其数学实现；绘制参考来自托管缓冲，不声称原版设备像素。[采样范围](../tests/fixtures/blockdebris24/README.md)、[数值报告](block-debris-source-report.json)。

## 权威与传输

10 种本地/TCP 对换组合通过普通瞄准/挖掘验证：50 片完成破坏、染色和季节叶色、整数格位置的严格 16 米距离门限、acting player 暂离 map 时仍收到效果、保存编号以及拒绝伪造碎屑输入。自然雷击另验四种有/无叶块、本地/TCP 对换组合，都收到完全相同的玻璃强度 2.5、125 片事件。

同 tick 的碎屑按每批最多 512 条合并发送，原有每次 256 条消息和队列/帧大小保护保留。1,025 条事件经过实际本地队列及 TCP Wire 后，恰为三个批次且内容无损；此传输压力测试的合成输入明确不是正常玩法证据。

真实独立生产服务端启动两次，两个 Python TCP 客户端只发送正常 Input/Save，依次挖掉玻璃、染色木块与含羞草叶。两端事件完全一致；保存后编号为 4，重启/重连保留编号且不重播旧碎屑。[组合报告](block-debris-authority-report.json)、[实际进程报告](block-debris-server-probe.json)、[完整权威套件](block-debris-authority-suite.json)。

课程仅在新隔离存档、Runtime 接管前准备世界，远程连接不能混用课程。视觉 seed 为独立流，不消耗玩法 RNG；保存单调编号，瞬态粒子不入世界存档。客户端在只读复制地形上计算碰撞，不可反向影响掉落、伤害、移动或区块。客户端重复/旧编号被丢弃。

## 原生绘制与存档

每个 burst 使用一个批量网格，所有 burst 共用预乘透明、写深度及零 alpha 丢弃材质，沿用导入 Blocks 图集与原版四分纹理。透明退化网格提前排队实际材质管线；退场时隐藏最后网格并在源逻辑下一次更新释放实体及 Mesh 资产，避免空网格反复上传。按权威会话时钟推进表现，暂停时冻结。这一时钟约定属于联机适配。

正常世界验收只发瞄准/挖掘 Input，不注入模型、材质 uniform 或后续位置。完成破坏、实际粒子画面、源 TTL 后资源归零分别检查；普通玻璃上方天空区域检出 449 个细边缘像素，等面积侧方天空对照为 0，排除了地形、手臂和准星。自然雷击另检查 125 片的创建及完整退场。[普通碎屑报告](block-debris-world-report.json)、[GPU 行为检查](block-debris-world-checks.json)、[自然雷击报告](lightning-world-report.json)。

正式大陆先复制到 target，用真实生产服务器、零客户端经过连续自动保存：世界年龄 **17733.47315081548**、154 条编辑和全部既有玩法数据保留，仅新增默认 `blast.state.next_debris=1`。正式窗口更新前另行备份。[存档报告](block-debris-ordinary-save-report.json)。

## 范围与复验

原版六邻 voxel 光照的构造数值已验；运行时仍使用获准的 Bevy 光照，未完成原版光传播。自定义世界调色板、非空家具设计、挖掘中途 0.35 强度的敲击节拍与原版挥手动画尚未接入，不能把完成破坏效果计为完整挖掘体验。手动雷击入口、冻融/物候、动物 AI、完整生存死亡流程、衣物关闭/重开、完整增强光照继续推进。公网鉴权/加密、弱网与自动恢复仍未完成。

```powershell
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo dev -- --verify-block-debris
cargo dev -- --verify-multiplayer
cargo dev -- --capture-block-debris-world --save-dir target/block-debris-native-fresh
python tools/check_block_debris_world.py --save target/block-debris-native-fresh/survival-block-debris-course-42.server.json
cargo dev -- --capture-lightning-world --save-dir target/block-debris-lightning-fresh
python tools/check_lightning_world.py --save target/block-debris-lightning-fresh/survival-lightning-course-42.server.json
# 直接运行二进制时，先把 target/dev/debug/deps 加到 PATH。
python tools/verify_block_debris_server.py --binary target/dev/debug/survivalcraft-bevy.exe --save-dir target/block-debris-tcp-fresh
```

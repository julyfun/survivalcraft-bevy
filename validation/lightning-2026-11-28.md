# 雷暴与服务器权威验收（2026-11-28）

当前协议 **18**。单人仍通过本地 ServerApp，主机与独立 TCP 服务器共用同一个 Core；自然雷击、点燃、爆炸、统计与存档均由服务器决定。客户端接收只读闪电状态与一次性事件，绘制折线、天空闪光并播放延迟雷声。93 项全量测试（含 ignored）、严格 Clippy、34 组权威回归通过。

## 原版对照

- 实际运行未改写的 `MakeLightningStrike`：44 组调用，40 组接受、441 次身体检查；严格冷却、已有闪电拒绝、水平听距与延迟、近/远雷声、静态世界、五类树叶、手动绕过树叶、身体点燃高度/距离、缺失 OnFire 组件和空间登记顺序均匹配。
- 实际运行未改写的 `UpdateLightning`：8 条序列、19,036 次采样逐次比较 RNG 和落点。覆盖满降水、整秒相位、有放回抽样、无效区块、零雷电强度、忙碌天空以及秋季首场强度 2。
- 实际完成原版 `DrawLightning`：6 组、13,590 个线顶点/索引、Gaussian 抖动、字节颜色与单帧衰减匹配；另有 72 个含闪光的原版天空颜色匹配。负坐标转换按参考 CLR 的饱和行为处理；原版种子零 Gaussian 的 NaN 边界保留并比较非有限分类。
- 两个导出器独立重采，5 个 JSON/gzip/manifest 文件逐字节相同；846 个既有受保护数据文件未变。

这里的线段参考是原版托管绘制缓冲，不是原版设备像素。原版排队雷声与实际 Bevy 音频播放分开验证。见[夹具范围](../tests/fixtures/lightning24/README.md)、[数值和权威报告](lightning-source-and-authority.json)。

## 联机与调试边界

天气按“降水 → 自然雷击 → 雾”更新，共用天气调度 RNG，保留原版零雷电强度时的抽样消耗。服务器对已加载、已完成生成的区块使用稳定排序；普通区块卸载机制继续运行。天空的玩法 RNG 与客户端绘制抖动分开，闪电衰减每个活跃服务器 tick 执行一次，避免客户端帧率或人数改变点燃、爆炸结果。这是权威联机所需的扩展，不能声称保留原版把绘制 RNG 和玩法 RNG 混在一起的整条随机流。

点燃调用既有服务端身体着火状态，爆炸进入既有服务端传播/伤害系统。原版统计的宽相位细节保留：候选区域中的玩家即使不满足精确点燃半径/高度，也会增加雷击计数。保存 RNG、事件编号和统计；读档清除瞬态闪电与冷却，会话时钟仍按原版归零。修复旧天气校验对原版秋季首场强度大于 1 的拒绝。

真实独立进程通过 2 次 ServerApp 启动与 3 个 Python TCP 客户端验证：同一次自然雷击、暂停时运输 tick 继续而闪光/世界时钟冻结、晚加入只显示闪光而不重播旧雷声、衰减同步、保存与重连统计、旧协议拒绝，以及伪造 Input 雷击字段只断开违规连接。[进程报告](lightning-server-probe.json)。本地/TCP 对换和有/无树叶的四种组合另验点燃、玻璃目标的爆炸破坏与存退。[组合报告](lightning-authority-report.json)。

`--lightning-course` 只在新隔离世界、Runtime 接管前准备地形、天气和固定 RNG；预先整理出生点搜索缓存，确保普通区块卸载不会改变测试的初始清单。接管后仅发送正常 Input/Save。玩家移动、晚加入引起的新区块仍由生产逻辑加载，不能假定清单一直固定。正式 ClientMessage/Intent 没有雷击、位置、生命或天气设置入口。

## 原生画面、声音与正式存档

6 组显式隔离的原版参数探针使用生产生成的 LineList 和只读深度/加法材质。检查满/半亮度、零/单次折线、雾遮蔽、细线范围和灰阶颜色；root 与预览程序的 6 张图片逐字节相同。它们是渲染管线行为检查，不是完整原版像素一致性声明。[报告](lightning-native-checks.json)。

普通本地 ServerApp 课程另以正常静止/视角输入捕获近距雷击；没有渲染参数或后续位置注入。只读状态驱动实际天空闪光与折线，画面检出 1,615 个闪电像素。原版距离延迟和 pitch 传入导入的 ThunderNear WAV，实际观察到原生 AudioSink；统计与身体伤害进入服务端存档。[生产报告](lightning-world-report.json)、[检查](lightning-world-checks.json)。不声称已经录制扬声器波形。

正式大陆存档先复制到 target，用实际生产服务器经历两次相隔 450 tick 的自动保存：世界年龄 **17733.47315081548**、154 条编辑及其他既有玩法字段完全保留。正式文件在隔离验收期间不变；再备份、启动 root 程序并检查实际自动保存，仅新增默认 lightning 状态与雷击计数字段，允许运输 tick/ack 推进。新版普通窗口已启动并响应，仍在暂停菜单。[存档报告](lightning-ordinary-save-report.json)。

## 复验与剩余范围

```powershell
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo dev -- --verify-lightning
cargo dev -- --verify-multiplayer
cargo dev -- --capture-lightning --save-dir target/lightning-native-fresh
python tools/check_lightning_native.py
cargo dev -- --capture-lightning-world --save-dir target/lightning-world-fresh
python tools/check_lightning_world.py --save target/lightning-world-fresh/survival-lightning-course-42.server.json
# 使用 cargo dev 以外的进程启动时，先将 target/dev/debug/deps 加到 PATH。
python tools/verify_lightning_server.py --binary target/dev/debug/survivalcraft-bevy.exe --save-dir target/lightning-tcp-fresh
```

普通方块碎屑的构造与服务端事件已覆盖，通用客户端粒子模拟/绘制尚未接入；不得计作完整碎屑效果完成。原版手动雷击的规范玩法入口、完整增强光照、冻融/物候、动物 AI、生存/死亡流程与衣物关闭/重开问题等继续推进。公网鉴权/加密、弱网与自动恢复尚未完成，当前真实 TCP 验收不能等同于公网条件已全部通过。

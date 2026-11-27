# 爆炸内核、原版掉落与动态后处理：2026-11-26

本阶段已有实际玩法变化：服务器挖掘与液体破坏统一使用原版 GetDropValues 覆盖规则，保留完整物品值、每条掉落数量及各方块/叶子的随机流。爆炸核心及后处理已通过原版程序集对照，但尚未接入实际世界；炉体保存的爆炸请求仍不会破坏地形或伤害玩家。

## 依据与结果

通过原版程序集的真实私有方法执行探针，未改写 SimulateExplosion、TryAddPoint、CalculateImpulseAndDamage、PostprocessExplosions、各 GetDropValues 或 Health/Damage/OnFire 方法。参照来自 `reference/Survivalcraft/Game/`，原程序 SHA-256 为 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`。完整程序、引擎、实体程序集及 BlocksData.txt 摘要在样本 manifest 中；运行时元数据也绑定 SHA-256。

| 对照 | 实际覆盖 | 结果 |
| --- | --- | --- |
| 压力与静态后处理 | 42 场景、41,957 个压力格、1,826 次地形变化、1,429 个碎片、840 组冲量/伤害、20,854 个可确定粒子强度、33 个初始火格及排队音效 | 全字段一致，向量最大误差 0 |
| 动态后处理 | 21 场景、252 个身体、1,029 个掉落物、84 个已有投射物、48 个掉落物转换、24 个新碎片 | 身体与物品状态、RNG、连锁请求和音调一致 |
| GetDropValues | 1,024 个内容 ID、104,370 次顺序调用；47 类纯位变换另做全部 262,144 种 data，即 12,320,768 次原版调用 | 物品值/数量、碎屑标记及每步随机状态一致 |
| 独立重复生成 | 三类样本压缩文件及 manifest；元数据摘要与来源验证 | 逐字节一致 |
| 服务器掉落 | 本地和 TCP 各正常采收 8 次棉花、观察者接收完整值和数量；各 64 次存退后继续掉落 | 种子多件单实体、棉絮、经验、共享 RNG 及旧随机流迁移通过 |
| 回归 | `cargo test-dev -- --include-ignored` | 47 项通过，0 忽略、0 失败 |
| 完整联机/编译 | `--verify-multiplayer` 与 `cargo clippy --locked --features dev --target-dir target/dev -- -D warnings` | 22 组联机验收和严格 Clippy 通过 |
| 普通原生构建 | `cargo build-dev` 后 `cargo dev -- --play`，默认 Vulkan，读取已有大陆存档 | 游戏及背包正常；原有编辑、背包和出生点保持一致；最终停在主菜单 |

详细报告：[静态对照](explosion24-reference-report.json)、[动态对照](explosion24-dynamics-report.json)、[来源/重复性/有效分支](explosion24-integrity.json)、[共享掉落权威验收](block-drops-authority-report.json)。

生产 CLI 的[合并报告](explosion24-combined-report.json)、[完整联机报告](multiplayer-report-explosion-drops.json)及[已有世界连续性检查](explosion-drops-existing-save.json)也保留。旧进程先正常退出并保存，再备份 `.pre-block-drops-2026-11-26.bak`，之后启动新构建。原生截图：[世界](explosion-drops-game-running.png)、[背包](explosion-drops-native-inventory.png)、[可继续游玩的菜单](explosion-drops-native-ready.png)。普通世界只做读档和界面验收；棉花采收、爆炸和破坏性探针均使用隔离场景。

## 保留的细节

压力场按原版 256³ 稀疏网格及两层数组枚举，前沿分三个队列并按轴延迟；不能用球形距离代替。阻塞格未立即标为已处理，后续压力仍可击穿。原版的基岩无限抗性、哈希放大、严格大于比较、f32 运算顺序、MathUtils.Pow 的 double 中间值及单位向量零值分支均保留。

碎片和采矿共享每种方块的掉落随机流。独立叶子随机流、经验的零小数概率抽样、栅栏隐藏颜色位、石堆的石块/经验/钻石/木棒及原版 debris=false 都已对齐。棉花种子的一条 Count=2 掉落仍是一件含两粒种子的独立实体；爆炸生成碎片则按原版每条 DropValue 只生成一个投射物。

后处理先做静态粒子和相邻方块通知/点火，再处理身体、掉落物、已有投射物，最后抽音调。无 OnFire 组件时不抽点燃随机数；无敌不阻止冲量和点燃。刚从掉落物转换出的投射物还会收到第二次冲量，而本次产生的碎片不再受同次爆炸推力。ApplyImpulse 累加速度冲量，不能再次除以质量。AddExplosion 的身体摇晃在连锁请求时也保留。

## 尚未完成与下一步

当前是原版 CPU 内核及动态响应对照，不能计为可玩爆炸完成。后续合批与投射物 CPU 规则已有新增对照：[投射物与合批阶段](projectiles-2026-11-26.md)。Update 各轴 ≤4 合批、远处请求延后与跨批碎片响应已通过；投射物飞行、射线、反弹、停止及实际 Save/Load 重置已有 39 场景证据。下一步补专用回调/熔断器并接入 Core，由同一本地/TCP 权威路径驱动世界变更、实体、快照与存档。

原版 Grass/Explosives 的 OnExplosion 回调、火格持续燃烧/蔓延、投射物碰撞、满 2,000 粒子池的随机替换、粒子动画/音频实际播放、完整生命/死亡/装备副作用及原生爆炸场景仍需做。现在的火格对照仅证明初始放置与 expandability，不能扩大为火系统完成。原游戏普通存档未用于破坏性实验。

# 世界炉火、火声与烧毁碎屑（2026-11-26）

本阶段继续复现 Survivalcraft 2.4.40.8 的世界表现，未缩小完整游戏目标。熔炉热量和烧毁地形仍由现有权威服务器决定，客户端只读方块和事件。

## 原版证据与实际行为

实际运行原版熔炉生命周期、`FireParticleSystem.Draw/Simulate`、`SubsystemFireBlockBehavior.Update`、`SubsystemAmbientSounds.Update`、`BaseSound.Volume/Play/Pause`，以及 `BurntDebrisParticleSystem` 构造/模拟和原版地形射线。代码和字段均来自相同安装版本的实际程序集。

- 熔炉 6 步生命周期、20 个实际可见性查询、240 帧 / 2400 个粒子状态完全一致。火焰中心为 `(x+.5,y+.2,z+.5)`，尺寸 .15，可见范围 16m；转向修改不会重启发射器；熄炉/拆除/卸载立即移除。营火仍使用 256m 范围并让旧粒子收尾。
- 世界火格的 720 帧距离强度扫描、复制列表/游标/余数、删除后重加和每次最多扫描 50 格均一致。客户端按自己相机和只读地形计算火声，和营火/身体燃烧取最大值共享一个循环音。
- 240 帧实际环境火声渐变、设置音量、0–1 饱和及严格可听阈值一致。探针的 Sound 对象没有 native voice，但原方法执行，未替换音量公式和 Play/Pause；没有声卡输出。
- 烧毁碎屑为原版 15 粒子，10 场景 / 1000 帧 / 15000 状态完全一致。包括随机初始位置/速度/寿命、碰撞反弹、重力、指数阻尼、累计 RGBA 字节衰减、纹理格、dt 上限和结束后一帧收尾；真实射线覆盖楼板、墙、树叶、半砖、内部起点、负区块和世界高度边界。
- 原版两轮、四个视点的实际烧毁回调证明每批最多 15 个碎屑系统、距离严格小于 24m，以及最多 4 次距离严格小于 16m 的燃烧音效。

四份 JSON 独立重复导出逐字节一致，GZip 解压、原版哈希和覆盖分支均已检查。见[完整性报告](worldfire24-integrity.json)、[字段报告](worldfire24-combined-report.json)及[样本说明](../tests/fixtures/worldfire24/README.md)。

## 联机边界与验收

协议升级为 **11**，新增服务器只读 `BurntDebris {cell,batch}` 表现消息；客户端不能请求烧毁或设置碎屑。客户端每个视点独立应用原版显示上限，服务器每个玩家独立应用燃烧音上限。单机继续使用原版火行为产生的 pitch；多客户端分散燃烧超出共享原版音效预算时，服务器按玩家持久化独立回退 RNG，保留相同随机范围。原来的共享火模拟 RNG 及其原版逐帧证据不变。

本地/TCP 两个方向都实际烧掉两片相距 100m 的木头，每名玩家均收到 40 个候选烧毁事件，各自选择 15 个本地碎屑系统并收到 4 次本地燃烧音；回退音频 RNG 存档恢复、非法效果意图拒绝均通过。见[权威验收](worldfire-authority-report.json)。另在真实生产无 GPU ServerApp 中，由独立 Python 双 TCP 客户端验证三炉由普通组件 tick 点燃、冷炉不变、木头权威烧毁、碎屑/声音两端收到及熔炉存档。见[独立进程探针](worldfire-server-probe.json)。

65 项测试全部通过，包含原有 624 份地形和一米登高等运动回归；严格 Clippy 和完整联机入口的 27 组验收通过，见[完整联机报告](multiplayer-report-worldfire.json)。

原生 Vulkan 画廊已实际观察：冷炉无火，热炉炉口有持续的小火苗；Play 后木块由权威阶段消失，出现散开的黑色/橙色烧毁粒子，并正常衰减收尾。保留[烧毁前](worldfire-native-before.jpg)、[碎屑爆发](worldfire-native-burst.jpg)、[后续帧](worldfire-native-burst-2.jpg)、[收尾与持续炉火](worldfire-native-after.jpg)及[观察记录](worldfire-native-report.json)。没有 panic 或 GPU 验证错误；本机仍有既有的 Vulkan SDK 缺失 JSON 层提示，不影响运行。

## 入口和仍待完成的部分

```powershell
cargo dev -- --verify-world-fire-effects
cargo dev -- --world-fire-course --save-dir target/worldfire-playtest
```

画廊使用独立 `survival-world-fire-course-42.server.json`。初始给熔炉放入真实矿石和燃料，由正常炉体更新点燃；一块木头处于已经排入烧毁队列的测试初始状态，Play 后由正常五秒火阶段销毁并发出效果。不会在客户端直接改方块或注入粒子。

生产客户端按收到的地形修订及稳定点顺序维护发射器和火声扫描，网络延迟和快照合并会影响表现开始的帧；这不是整帧像素级一致的证明。碎屑保留原版字节衰减，光照由已批准的 Bevy PBR 提供；原版动态模拟光照尚未完整实现。原生设备声学、雨雪/温度环境、温度计、避火/奔逃 AI、完整健康/死亡、其他专用机制和 UI 继续推进。

普通 9217 存档在重启前备份为 `.pre-worldfire-2026-11-26.bak`，最新开发构建已经以正常 `--play` 打开并验收 HUD。全部地形编辑、工作台数量和全部背包槽均与备份一致，新音频随机流缺省状态已初始化。验收后留在主菜单待玩，避免无人操作时继续消耗生存数值；游戏窗口仍打开。见[普通存档检查](worldfire-ordinary-save-report.json)。

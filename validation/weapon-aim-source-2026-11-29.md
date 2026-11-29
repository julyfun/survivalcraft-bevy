# 武器瞄准与发射：原版执行门禁

本阶段建立接入前的源执行对照。`weapon_aim` 只在 **cfg(test)** 编译，正式游玩的瞄准、射击、远程命中与仇恨/击杀归属仍未接入。已有 G 面板/拖弦/装填保持；协议 **35**、最大存档格式 **7**、权威 Core/Runtime/本地与 TCP 传输和编译加速配置均未改。

原版程序为 Survivalcraft **2.4.40.8**，EXE SHA-256 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`，Engine DLL 为 `785a029edade565db29ad1aa6044cdb04674943c4dfdbf437d7ab2c0e7919fcc`。原方法没有替换/补丁；控制初始组件、库存、眼位、身体基向量、游戏时钟与中心射线，执行真实三种 OnAim、FireProjectile、DamageActiveTool、原库存、地形/拥有者查询、火箭回调、声音队列、模型指令、ShowAimingSights、统计和火枪粒子构造。

源夹具含 **206 条/566 帧**和独立 **102 组发射**。覆盖普通/创造、所有支持的箭/弩箭/枪弹、空装填和各火枪阶段、零/部分/满拉力、取消、连续持有/释放、周期/击锤/疲劳边界、蹲伏、力量/继承速度、千秒回绕、不同随机种子、灯光与未用数据位、超耐久/损坏、近墙及浸水。102 组包含无拥有者/有拥有者、零速度、正负轴、不同尖端长度、火箭、墙体与反向射线起点位于拥有者内；实际 **82 成功/20 拒绝**。

对照模块按原调用顺序生成发射请求，回调通过共用地形射线与原版拥有者边界公式返回是否成功。成功后才耗箭；每帧比较实际库存/计数、随机状态、原声音/消息队列、投射物数值/拥有者/停止策略/火箭烟迹、第一/第三人称指令、准星方向/可见性、后坐力、粒子类型及成功投射物统计。三种武器共成功创建 **105 件投射物**、排入 **187 条声音**。数值比较结果由 `weapon-aim-source-report.json` 和 `weapon-launch-source-report.json` 记录，不能用测试适配器的回调冒充正式服务器实现。

源导出两次独立进程的原始 JSON 与清单一致：`target/weapon-aim-reference-body-final`、`target/weapon-aim-reference-body-repeat`。原始 SHA-256 为 `f1837f3cc6f180648a72901a1f5e6da58bc0550b3fa023d8175048184d9923e4`；新夹具位于 `tests/fixtures/weapon-aim24`，历史数据不重导覆盖。REA 原始检查结果保留于忽略目录 `reference/rea/WeaponAim24-*`，提交摘要覆盖 **435 个方法**，两程序集均完整、无未匹配类型、无指令截断。

门禁发现并处理的错误：

- 火箭最大持续期在两个 JSON 序列化器中使用不同十进制表示。测试适配器现在按原 f32 位比较，而非比较中间 JSON double；原夹具未改成期望值。
- 尖端长度是方块字段，与弹药数据位无关。适配器从原执行矩阵按 contents 查询，修复散弹丸查询缺项。
- 初始原版身体的 CanCrouch 默认为 false，CrouchFactor setter 会把非零请求归零，导致早期三个“蹲伏”轨迹实际相同。测试比较准星方向抓到约 0.013 的差异；现先设置 CanCrouch，并保存/校验 setter 后的实际上下文。独立 `probe_weapon_body_context.ps1` 重现 **8 组**真实 setter/包围盒行为，见 `weapon-aim-body-context.json`。失败夹具 SHA `9ecc1a74240e92b1c340dd7a6419f05057d6348b3d3f792e0c3d363b1d3f8bbf` 存于 `target/weapon-aim-before-crouch`，不替换失败证据。
- 超耐久探针暴露“没调用磨损”与“调用 DamageActiveTool(0)”不能合并：后者仍可能破坏超损耗物品。领域输出改为 `Option<u32>`；弓完成可返回 Some(0)，未触发的分支返回 None，保持原调用区别。
- 持续瞄准方向对照抓到火枪疲劳晃动误用了弩的 0.15 系数，现改为原版 0.2；不放宽方向误差门限。

全量 **210 项通过、零失败、零忽略**，严格 Clippy（all-targets、warnings deny）、格式和 Python 审计通过；566 帧中的 **3,606 组向量非一致分量为 0、最大绝对误差 0**，102 组发射位置也逐位一致。**2,622 份**历史数据/夹具/验收保持，回归生成的 18 份旧报告另存 `target/weapon-aim-historical-regenerated` 后恢复原字节。普通存档 SHA 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。

完整检查结果由最终 `weapon-aim-audit.json` 登记，日志为 `target/weapon-aim-full-tests.log`、`target/weapon-aim-clippy.log`。审计对报告中的零误差和浮点逐位一致再次强制检查；复查命令：

```powershell
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo fmt --all -- --check
python tools/check_weapon_aim.py
```

这些是直接 OnAim 调用，超时轨迹刻意保留返回取消请求后的显式探针，未运行 ComponentPlayer 的完整动作调度。未证明真实键鼠、视口投影/绘制、GPU framebuffer、原音频设备输出或 GunSmoke/烟迹粒子模拟。控制眼位在蹲伏探针中保持不变，不冒充玩家的自动眼位动画。声音比较为队列/音高/衰减/延时，受控 CreatureSounds 未配置 Moan 音色，疲劳呻吟的实际变体/播放仍待接入。噪声接收者为空，不能视为动物听觉接入。

下一步必须按[正式接入要求](../docs/weapon-runtime-integration.zh-CN.md)，把逻辑阶段、服务器时钟/随机流、库存变化、发射及只读瞄准视图接入同一共享 Core，补等级/动作等待/取消/超时阻塞、发射者归属、动物受击和真实本地/双 TCP/原生窗口课程。单人仍使用本地 ServerApp，不增加客户端改库存/伤害/投射物的旁路。移动 UI/触控保持远期；原因枚举不含语言键，设备与表现不进入领域规则。

# 服务端食物／耐力、疲劳移动与喘息（2026-11-28）

协议升级为 **22**，仅增加可缺省的只读玩家生理视图；Input、Target、Intent 和 ClientMessage 命令格式保持不变。单人本地 ServerApp 与独立 TCP 服务器共用 Core，正常控制输入端、Runtime/LocalHost/Wire 和普通 HUD 未改。客户端只复制生理结果，播放自己角色的原版非空间喘息循环；没有增加耐力设置、位置设置、求生跳跃或时钟设置命令。

## 本阶段实现

服务端先从上一帧耐力、等级和衣物计算因子，再执行食物与耐力，之后温湿度、衣物、掉落物、所有 Locomotion 和 Body。每次耐力／食物加减都按原版单独截断，消耗读取上一帧请求的 WalkOrder／JumpOrder，包含空中请求、蹲行和挖掘。力量、走速、水中视线移动和普通跳高使用该帧缓存因子；不增加“耐力为零禁止跳”的规则。梯子跳离继续使用基础跳速。

接入食物基础／移动／水中／请求跳跃／挖掘消耗、饥饿阈值通知、50s 饥饿伤害／FoodFlash 事件、satiation 每秒衰减、休息恢复、疲劳提示、低水中耐力的 5s 伤害与随机求生跳跃、暂时 +0.6 密度和喘息音量／音高。密度加减保留原版 f32 余量；例如 0.8 + 0.6 − 0.6 后为约 0.80000007，不每帧强制重置。喘息真正使用导入的 HumanPanting.wav 和 Bevy AudioSink，恢复后销毁循环。普通 HUD 未增添原版不存在的耐力条。

旧存档的生理状态保持缺省 None，暂停世界不会因此新增字段。活跃时创建服务端状态，持久化 stamina、satiation 和独立随机流，food 沿用玩家现有保存字段。读档恢复前值缓存，清除上一帧命令、衣物运动提示、密度修正、喘息和因子缓存；重置身体密度后再正常推进。新增状态及旧身体均先验证。

## 实际原版与数值证据

- **30 组／15,250 帧／167,750 次**标量位比较通过，含全部六种模式、等级／衣物反馈、门限、疾病／睡眠参数和模式切换。实际原版 GUI、FoodBar、健康、随机流、satiation、**10** 条通知声、**9** 次伤害和 **30** 次自动水中跳跃请求均纳入。原版食物／耐力方法直接执行，没有复制 Rust 方程作为预期值。
- 三份确定性数值／manifest 文件独立重采逐字节相同。原版 RealTime 无 setter：初始化 Stopwatch 起点偏移，保留未修改的 getter，并记录实际调用前后时间窗。声音属性／密度另有非确定性的实测文件，不混入逐字节重采结论。最大实测窗口约 **2.59ms**；音量／音高落在可能噪声区间内，区间外误差 **0**，密度窗口无歧义。检查浮点舍入容差为 1e-6，不声称原版设备波形。
- **9 组／3,841 帧**实际因子 → 食物／耐力 → Locomotion → Body 联动通过，覆盖步行、鞋子、反复请求跳跃、疲劳恢复、低耐力水中求生、浮力和蹲行。记录原版实际时钟窗，数值回放用窗中点；驱动速度、位置／速度、密度、眼高、浸水与蹲姿最大误差 **0**（3e-5 容差），食物／耐力／因子与随机流也匹配。实际 HumanModel 眼位采用 Bob=0；不计完整动画或完整玩家控制器。
- REA 对 **11** 个方法完整静态检查，包括 Food/Stamina setter、UpdateFood/UpdateStamina、密度修正、Load/Save 与等级因子。原版 Load/Save 本阶段是 CIL／源码依据，不将其静态检查冒称为原版实际加载执行。

见[因子／消耗与时间窗](metabolism-source-report.json)、[完整身体联动](metabolism-body-report.json)、[重采](metabolism-repeat-evidence.json)、[REA](metabolism-rea-evidence.json)和[夹具范围](../tests/fixtures/metabolism24/README.md)。

## 生产路径验收

**118 项**全量测试（含 ignored）、严格 Clippy、**41 组**完整权威回归通过。本地／TCP 拥有者对换，共六例：从正常满耐力靠普通请求疲劳、喘息、疲劳挖掘、休息和移动恢复；以及开服前初始化的原版低水中参数、零食物参数。水中发生服务端求生跳跃／重密度，零食物在 50s 之前不掉血、首次事件扣 0.05 并发出通知和 FoodFlash；旁观者只读同步、确认保存和原版瞬态清理均通过。目标取自客户端实际收到的区块；有效完整 Input 附加八种生理字段均被拒绝。见[六例权威](metabolism-authority-report.json)和[完整套件](metabolism-authority-suite.json)。

两个真实独立服务器进程、两个 Python TCP 客户端，从耐力 1 正常反复跳跃而疲劳。疲劳状态收到 Save 确认后实际关闭／重启，位置、食物、耐力、satiation 和 RNG 保留，旧喘息先清除；正常输入重新播放当前喘息，休息恢复后停止，并恢复行走速度。实测疲劳／恢复的倒退行走平均速度约 **1.12／1.90m/s**。没有运行中设置耐力、姿态或时间的操作。见[真实进程报告](metabolism-server-probe.json)。

原生窗口从正常满耐力完成反复跳跃、疲劳提示、喘息、同样一秒倒退、休息和恢复后倒退。实际播放一个喘息循环并停止，观察 **2,222 帧** AudioSink，实际音量／速度等于服务器参数；HumanPanting 的 PCM／格式还原哈希等于原始 SoundBuffer。恢复后行走距离约为疲劳时的 **1.77 倍**。最终正常暂停 Input 再确认 Save，存档位置与只读相机位置按 f32 位一致。见[原生报告](metabolism-world-report.json)、[检查](metabolism-world-checks.json)、[疲劳截图](metabolism-tired-world.png)和[恢复截图](metabolism-recovered-world.png)。不声称整屏原版 GPU 像素或扬声器波形一致。

原版固定因子移动／梯子数值课程使用其实际原版创造世界，以保持 SpeedFactor=1 参数范围；正式生存、原生和真实 TCP 路径仍启用耐力。生存液体读档回归改为两个真实读档副本的 90 tick 接续，保留原版清除 LastWalkOrder/LastJumpOrder 的语义，不再要求“不断档”和“读档”身体无视疲劳而完全相同。安全移动边界改用本阶段实际原版食物／耐力／身体联动的 31 帧基线，容差从 0.001 收紧至 3e-5。

协议与结构核对、历史 **849 份**数值文件和共 **902 份**夹具／数据目录中的已跟踪文件保持不变，见[架构报告](metabolism-architecture-report.json)。三个实际 CLI 组合拒绝课程冲突或远程开课，场景仅在显式参数、新存档且 Runtime 接管前创建。普通大陆私有副本实际运行 930 tick，自动保存相隔 450 tick，世界年龄 **17733.47315081548**、**154** 条编辑及既有玩法字段均不变，没有增加兼容忽略字段。见[隔离检查](metabolism-cli-isolation.json)及[普通存档](metabolism-ordinary-save-report.json)。

普通游戏已在备份、正常关闭后用根目录新版重新启动并保持暂停。根程序与隔离构建的原版对照 CLI 输出相同，实际新自动保存推进传输 tick；世界年龄、154 条编辑及规范化玩法字段保持一致，旧角色的生理状态字段继续缺省，不在暂停时自动写入。见[普通游戏重启核对](metabolism-ordinary-restart-report.json)。

## 适配和后续范围

原版墙钟噪声改用服务端共享 tick/HZ，暂停时不推进生理更新；周期事件仍用权威会话 GameTime。独立生理 RNG 持久化以便服务端接续，暂不声称完整原版睡眠／疾病／Eat 的随机调用顺序一致。客户端菜单／静音沿用项目现有音频静音策略。

正式角色仍为 Male1，女性／疾病／睡眠参数只有原版内核证据；完整角色选择、疾病和睡眠状态机、完整 Eat／恶心与食物多样性、被动经验／升级声、完整 Health.Update、死亡与复活流程、人物 Bob／动画和完整原版 HUD 仍需推进。现有氧气／伤害／立即复活原型未被当成完整原版生命系统；ResilienceFactor 也未强行套用到旧攻击原型。FoodFlash 事件已同步，完整原版 FoodBar 绘制仍属于 HUD 阶段。骑乘、动物感知、冻融／物候、完整增强光照和公网鉴权／加密／弱网恢复保持后续范围。


```powershell
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo dev -- --verify-metabolism
cargo dev -- --verify-multiplayer
cargo dev -- --capture-metabolism --save-dir target/metabolism-native-fresh
python tools/check_metabolism_world.py --save target/metabolism-native-fresh/survival-metabolism-course-42.server.json
python tools/verify_metabolism_server.py --binary target/dev/debug/survivalcraft-bevy.exe --save-dir target/metabolism-tcp-fresh
python tools/check_metabolism_architecture.py
```

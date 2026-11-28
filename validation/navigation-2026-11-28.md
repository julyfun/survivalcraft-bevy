# 原版动物驾驶、自动跳跃与运动层（2026-11-28）

协议仍为 **25**。Input / Target / Intent / ClientMessage、Runtime / Wire / Player、
客户端接收器均未改。Pilot、AutoJump、NPC Locomotion 和随机状态属于共享 Core；
最终位置只由真实身体积分产生。客户端没有设置动物目的地、速度、生命或时间的入口。

## 本阶段范围

替换旧放牧控制器的直接转向和速度驱动，接入原版驾驶层的更新间隔、缓存命令、
抵达/卡住检测、身体避让、地面危险扫描、转弯、飞/游/步行命令；自动跳跃保留
碰撞方向、严格阈值、禁跳方块、侧方/头顶空间和马的 **0.7** 跳跃强度。
NPC Locomotion 按原版顺序更新转向、四元数、速度、重力/阻力标志及跳跃/脚步。
每个动物的三种移动速度在组件初始化时各自乘原版 0.85～1 随机系数。

**高层目标仍由此前的简化放牧生成器提供**；本阶段不宣称 BehaviorSelector、
WalkAround、LookAround、完整 Pathfinding/A-star、进食/逃跑/攻击已经完成。
77 套参数不代表 77 种动物已经实现完整行为。当前正常生成仍主要是牛和马。
坐骑/VR、完整噪声接收者、冰嵌入、Body 水中摇摆等继续补齐。

原版 Vector2/3.Normalize(0) 返回 UnitX；矩阵 Forward 的负零会影响 atan2，
不能用通常的零向量归一化规则替代。三次速度系数的浮点运算保留 `1 - .85` 的顺序。
身体的 SmoothRise 标志现在接受 Pilot 控制，普通玩家的默认值保持 true。

保存服务端四元数和两条独立随机流；原版未保存的驾驶/运动缓存读档重置。
旧暂停存档不新增导航状态，已有导航状态也在恢复活动后才初始化并抽取三次速度。
这种惰性初始化用于保留移植版暂停语义，是明确生命周期适配，不冒充原版 Load 时序。
原版身体使用的 Engine 帧时钟在耦合探针中声明为服务端模拟钟；同样明确区别于
原版独立墙钟调度，不修改原版方法或对照输出。

## 原版对照

实际原程序集运行 **14 条 Pilot / 1,404 帧和 176 次安全查询**、
**18 条 AutoJump / 972 帧**、**12 条 Locomotion / 1,440 帧**，
以及 **5 条完整联动 / 1,500 帧**。最终命令、运动和耦合数值最大误差均为 **0**；
离散状态、时钟和随机流一并比较。牛和马都跨过一米墙，牛脚最高 66.0011597，
马最高 66；两米墙和禁跳危险方块前停步。

从实际数据库抽取 77 套继承参数、258 种方块属性，对每个方块调用 262,144 种
ShouldAvoid 数据值，共 67,633,152 次并压缩周期/区间。这是原版提取量，
不混称 Rust 已逐值比较全部组合。REA **20 个方法**无截断，八份夹具独立新进程
重采逐字节一致。见[探针说明](../tests/fixtures/navigation24/README.md)、
[Pilot](navigation-pilot-source-report.json)、[AutoJump](navigation-autojump-source-report.json)、
[运动联动](navigation-motion-source-report.json)、[REA](navigation-rea-evidence.json)和
[独立重采](navigation-reference-reproduction-report.json)。

## 正式路径验收

课程几何、动物和玩家初值均在 Runtime 接管前创建。之后只有普通 Input / Save；
没有逐帧注入位置、目的地、碰撞、跳跃、时钟或健康。两次真实独立服务端进程、
两个普通 TCP 客户端，在 **191 个共同 tick** 的动物视图一致。服务端自主跨过一米墙，
另两头分别被两米墙和仙人掌挡住，均未受伤；确认保存并实际重启后身体、四元数和
随机流保留，暂停不推进，活动后按原版加载规则取得新速度。
见[真实 TCP](navigation-server-probe.json)与[架构核对](navigation-architecture-report.json)。

原生图形课程确认一米跳上/越墙、两米受阻和仙人掌前停步，实际产生 **10 个 AudioSink**；
两个声音的 PCM/格式哈希与原版一致。三张截图已检查，见
[跳上一米](navigation-one-metre-world.png)、[越墙](navigation-crossed-world.png)、
[受阻](navigation-blocked-world.png)、[原生报告](navigation-native-report.json)和
[检查](navigation-native-checks.json)。截图证明正式路径表现，未与原版 framebuffer 做像素比较。

**127 项全量测试（含 ignored）、严格 Clippy、41 组权威回归**通过。
933 份历史夹具/数据不变。普通世界私有副本跑 930 tick，正式窗口备份、正常关闭、
重建并暂停重开后继续自动保存；年龄 17733.47315081548 与 154 条编辑不变，
比较未新增忽略字段。见[测试](navigation-test-report.json)、
[权威回归](navigation-authority-suite.json)、[普通副本](navigation-ordinary-save-report.json)和
[普通重启](navigation-ordinary-restart-report.json)。

下一步继续原版动物行为选择、随机游走/观望和寻路；服务器架构继续沿用，
局域网/公网基础 TCP 路径已有，但公网鉴权、加密与弱网仍未完成。

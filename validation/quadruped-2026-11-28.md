# 四足步态、受伤材质与尸体淡出（2026-11-28）

协议 **25**，仅增加可缺省的只读 CreatureView.pose。Input / Target / Intent / ClientMessage、ServerApp / Runtime / Wire / Player 与客户端接收器未改。共享 Core 在全部身体积分之后评估四足模型，决定步态相位、起伏、腿/头颈角度、伤色、死亡阶段和透明度；客户端只插值根位置并应用骨骼和独占材质，不改碰撞盒、健康或 AI。

## 替换的近似

移除统一正弦摆腿和客户端自行推进的死亡阶段。按原版带符号的前向速度或 SlipSpeed 区分步行、小跑和疾驰，保留严格 > 门限、前后腿不同角度、相位偏移、身体起伏、头部微摆、头颈分配和 12*dt 平滑。Cow / Horse 使用各自原版参数。停止、悬空、入水、倒退、死亡腿角衰减均走实际分支。

普通材质脚步、原版自定义马蹄声与疾驰声由服务端选择，按权威听点分发，客户端使用现有真实音频队列。疾驰在水材质上不播，不错误重置未成功播放的脚步相位；动物没有玩家的湿脚层。

受伤因子在收到 HealthChange<0 时设 1，再每秒减 3；生成和消失各用原版 2s、累计世界年龄与 Spawn/Despawn 时间计算透明度。每头动物克隆并复用自己的雾材质，避免共享纹理材质串色；透明阶段切换预乘混合，移除后释放自有材质。

按原版，步态、腿角、起伏、进食/顶撞和伤色是瞬态，读档重置。生成时间保存，尸体淡出仍按保存的权威 DespawnTime 接续；不会因为读档重新开始两秒计时。独立表现 RNG 的持久化是明确联机适配。旧移植存档没有生成时间时，首次活动将既有动物视为已经完成生成；暂停旧世界不添加模型状态。

为共享服务器结果，Update / Animate 在 30Hz 权威步长评估，所有客户端接收同一 Pose；不声称与原版可变渲染帧率的完整画面逐帧相同。原版进食和顶撞参数已对照，生产的完整感知/进食/攻击行为仍未接入，不能据此宣称动物 AI 或实际攻击完成。

## 原版证据

实际 DatabaseManager / ValuesDictionary 取得 **46 套**完整继承参数。Cow / Horse / Giraffe 的 **15 条轨迹、2,700 帧、17,100 个绝对骨骼矩阵**，覆盖三种步态、严格速度边界、负速度/打滑、悬空/涉水、头颈、进食/顶撞、受伤、死亡及生成/消失。实际 **55 次**声音的名字、音量、音高、时间与随机流匹配。原版新组件的瞬态初值用于 **15 次**读档重置对照。

另实际调用 Engine.MathUtils.DegToRad 并记录 **12 组位模式及原始 IL**，发现其运算顺序是先除 180，再乘 float PI，修复预乘系数产生的一 ULP 头角差异。最终标量最大误差 **0**，矩阵平移最大误差 **7.629e-6**，旋转/缩放最大误差约 **2.62e-9**。矩阵平移按 y=65 的一个 float ULP 设置 8e-6 容差，旋转/缩放单独用 1e-6；标量和矩阵误差分别记录，不混称全字段位一致。

四份源夹具在独立新 PowerShell 进程重采一致。REA 完整检查 **20 个方法**，静态 CIL 与实际运行证据分别保留。数据库中的 Alpaca / Alpaca_Shorn 在当前原始导入目录缺模型，Neck 元数据保持 null，不伪造缺失资产；46 套参数不代表全部动物已可生成。见[原版报告](quadruped-source-report.json)、[重采](quadruped-reference-reproduction-report.json)、[REA](quadruped-rea-evidence.json)和[探针范围](../tests/fixtures/quadruped24/README.md)。

## 正式路径验收

所有初值在新课程、Runtime 接管前准备：三头健康但悬空的牛；另有正常地面的牛与马，声明初始 8m/s 动量以覆盖高速到步行的过渡。之后只有普通 Input / Save，无运行中设置位置、速度、血量、动画时钟或材质数值的入口。

第一次原生验收暴露旧简化放牧控制器只查生成高度，无法识别人造平台，最终阶段 0 超时。已修复为检查当前位置附近的实际支撑方块，最终运动/碰撞仍走原版身体积分。该控制器仍是已有的简化放牧，不算原版 Pilot/Pathfinding/各行为 AI 已复现。修复后的正常路线完成行走、三头坠落受伤/倒伏、三具尸体独立淡出和移除。

两个真正独立服务端进程、两个 TCP 客户端核对共同 tick 的相同动物 Pose；普通脚步/马蹄声、三死者和两存活者的材质因子独立。淡出中途确认保存并实际重启，身体、生命、掉落/生成时间和音频 RNG 保留，原版动画瞬态重置，透明度继续到实体移除；旧死亡粒子不重播，两玩家未受伤。见[生产 TCP 报告](quadruped-server-probe.json)及[架构边界](quadruped-architecture-report.json)。

原生窗口确认 **30 个活动骨骼**、三套独立伤色/淡出材质、移除后仅余两套自有材质、**13 个实际 AudioSink**；六个真实播放资源的 PCM/格式与原始目录 SHA 匹配，包含 CanterDirt、HoovesStone 和 Stone。四张截图已检查行走、受伤、淡出和移除，存活动物未串色/透明。见[原生报告](quadruped-native-report.json)、[检查](quadruped-native-checks.json)、[行走](quadruped-walk-world.png)、[伤色](quadruped-injury-world.png)、[淡出](quadruped-fade-world.png)及[移除](quadruped-removed-world.png)。不将材质/骨骼计数代替原版 framebuffer 像素比较。

**124 项全量测试（含 ignored）、严格 Clippy、41 组权威回归**通过；普通存档记录见[测试](quadruped-test-report.json)、[权威回归](quadruped-authority-suite.json)、[普通副本](quadruped-ordinary-save-report.json)与[普通重启](quadruped-ordinary-restart-report.json)。

## 继续推进

完整动物生成、感知/寻路/奔逃/捕食、实际进食与攻击伤害、攻击者倒向/经验、人形尸体、眼睛与随机观望、完整人物动作、原版水前/水后透明分层、模拟光照、完整 UI/出生搜索、Eat/睡眠/疾病以及公网鉴权/加密/弱网仍待继续。当前使用增强 Bevy 光照，没有宣称原版完整 GPU、设备波形录音或完整动物系统完成。

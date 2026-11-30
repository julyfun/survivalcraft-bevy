# 暂停、加载、南瓜、耐久条与睡眠复测

本批对应五条用户反馈。四项表现已实现；主动睡眠偏慢已追溯到原版逐帧批处理与 30 Hz 服务端之间的调度差异，现已在权威端适配。`users.md` 不修改，既有功能保留。

## 实现

- 暂停改用原版 GameMenuDialog 的结构：上方信息区域，下方横排“继续／退出／…”三个 160×60 按钮，左右边距各 8，信息区域和按钮行相隔 10。信息区域和按钮外观使用原版 BevelledRectangleWidget 的实际 Draw 队列。继续显示权威世界累计生存天数；既有设置、帮助放在更多中，Escape 先关闭更多，再恢复游戏。完整统计和更多项目仍未补齐。
- 加载使用独立黑底页面，居中的 24 号标题、24 像素间距和横向五个 12×12 方格，格间距 10。进度依赖实际服务器连接、地形网格和 GPU 准备情况，进入世界仍由原有 CPU/GPU 就绪门控决定。旧世界的迟到回执不能填满新世界的进度条。
- 工具和衣服共用竖排三格耐久条：12×12、无格间距、左下角各留 4 像素、从下往上填充，每格采用原版颜色混合，使用 ProgressBar 图集区域。耐久比例遵守原版 `(Durability-Damage)/Durability`，不再拉伸一根横线。颜色或贴图不变时不重复标记图像更新。
- 普通和腐烂南瓜使用原版 PumpkinBlock／RottenPumpkinBlock 的实际模型、UV、顶点色及八个生长阶段的碰撞盒。芽和藤使用现有十字面渲染，并按原版分支选择灰色纹理 11 或白色纹理 28。放置时保留生长数据，避免误用楼梯朝向规则。

四项显示调整不把配方、背包或世界时间交给客户端计算。单人仍启动真正的权威 ServerApp；南瓜碰撞使用服务器与客户端共享的原版数据表。协议保持 41，存档最高格式保持 13。

## 来源

原版 2.4.40.8，Survivalcraft.exe SHA-256：`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`。

`tools/inspect_feedback_ui_reference.mjs` 通过未修改的 REA managed inspector 检查 BasePumpkinBlock、GameLoadingScreen、GameMenuDialog、ValueBarWidget、InventorySlotWidget：105 个有方法体的方法，完整覆盖，无截断。`tools/export_feedback_ui_reference.ps1` 执行原版 ValueBarWidget.Draw 和暂停控件 Draw；`tools/export_pumpkin_geometry.ps1` 执行原版 Initialize、GetSize、GetCustomCollisionBoxes、IsFaceTransparent。全量 IL、运行队列和图像留在本地忽略目录，仅提交运行所需的两份小型明文网格数据，没有新增压缩产物。

三格耐久颜色对照原版实际 Draw 的 0、1/6、1/2、5/6、1 五种值，保留 float 运算顺序和字节截断行为；例如满格顶部可能产生 `[32,127,0,254]`，而非简单硬编码绿色。

## 睡眠：原版机制与服务器适配

用户提到的 8–10 秒只作为体感参考，没有设为游戏常量。REA 对 SubsystemTime、SubsystemUpdate、GameScreen、GameManager、ScreensManager、SettingsManager、Program、Engine.Time、Engine.Window 和 Display 共 305 个有方法体的方法完整检查，零截断。原版默认 PresentationInterval 为 1，窗口渲染回调驱动游戏更新；没有据此声称原版固定运行于 60 fps。

`tools/export_sleep_scheduler_reference.ps1` 直接执行未修改的原版 SubsystemUpdate.Update 和 SubsystemTime.NextFrame，控制 Engine.Time.FrameDuration 与玩家健康／睡眠因素，其他 updateable 列表为空。15 条课程、1800 次原版调度调用确认：

| 原版参考帧率 | 一人或全员完全睡着 | 有存活玩家醒着 |
| --- | --- | --- |
| 30 fps | 约 30 倍 | 约 1 倍 |
| 60 fps | 约 60 倍 | 约 1 倍 |
| 120 fps | 约 120 倍 | 约 1 倍 |

原版达到全员完全入睡门槛后，每帧执行 20 次、每次推进 0.05 游戏秒。因此原有 30 Hz 服务器每秒只执行 30 批，比 60 fps 的参考情况慢一半。原始 TimePolicy 内核和原始对照样本保留；权威端另以稳定的 60 Hz 参考频率适配原版批处理，在 30 Hz 网络循环中分配 40 个 0.05 秒小步。60 Hz 是服务端稳定参考的适配选择，不是对原版帧率上限的断言。

预算每个小步重新读取原版策略；有人醒来、受到伤害醒来或新玩家加入后即可退出加速。保持所有在线存活玩家完全入睡才加速的门槛，入睡淡出中也不提前加速；死者按原版规则排除。正常活动、网络输入频率和网络 tick 不提速，客户端不能指定世界时间。世界模拟整体执行，包括炉子、身体、动物和环境，未只移动太阳。

自动醒来继续使用原版的体力恢复、至少睡 180 游戏秒、进入白天、受伤／湿身等条件。子夜课程检查的是原版 DayStart 和实际游戏时间，允许固定小步与醒来淡出的过渡误差，未用现实秒数强制叫醒。

`tools/verify_sleep_wall_clock.py` 另用私人场景、普通 TCP Sleep/Input/WakeUp 指令和 monotonic 时钟测量主动睡眠、自然昏睡、子夜到白天，以及双人同时睡眠。双人课程在 Runtime 之前通过正常 Core.join 准备两个角色，运行后使用两个真实 TCP 客户端，检查一人醒着、第二人入睡淡出、全员睡着、第二人醒来和断线的速度。未在运行中改写 Core、Session、玩家状态或摄像机。

## 最终验收

- 391 项全量测试通过，零失败、零忽略；含原版睡眠组件对照、双人门槛、子夜自动醒来、睡眠存读、1 米跳跃和新增加载页实际构建检查。之后仅调整了私人 HUD 验收场景的初始朝向与物体摆放，重跑了原生回放；生产玩法没有由该场景设定。
- 严格 Clippy、开发版构建通过，继续使用 Bevy dynamic_linking 开发加速。
- 8 个私人原生窗口进程共 105 张图像：中英文存档／暂停主流程 78 张、独立五格加载 3 张、创造／生存及 DPI 1／2 的 HUD／背包／身体／合成 17 张、主动睡眠与自然昏睡 7 张。回放使用普通键盘／拾取事件，未声称物理鼠标操作。已人工查看暂停、加载、南瓜和装备条图像；普通及腐烂南瓜均为实际地形网格。
- 最终程序另通过 4 个真实 TCP 睡眠课程，含双客户端并发入睡、入睡淡出时不加速、醒来回退及断线重评。具体 monotonic 计时见本地 `target/feedback-sleep-wall-final-v3/report.json`；没有按体感秒数强制结束睡眠。
- 1142 份既有运行数据／对照样本、19 个旧试玩程序、`users.md`、原始世界和正在运行的旧预览均通过 SHA-256 保留校验。未新增压缩归档。为编译空间对本轮已结束使用的测试缓存启用了可逆 NTFS 压缩，3655 个缓存文件逐一验证内容未改变。

原生证据：`target/feedback-pause-loading-native-final-v3`、`target/feedback-durability-pumpkin-native-final-v3`、`target/feedback-sleep-native-final-v3`。原版调度两次独立执行的导出完全一致，SHA-256 为 `a7ec0454b80ffebf169fc32c0b0ea6d5d713473dd825ca0d16e5560287853181`；南瓜运行网格导出 SHA-256 为 `714b1facdb1dac9681e9187db9edc27496cddf4344229b81d0fd9fcf61e907dd`。

最终程序计时：主动睡眠 58.00 倍，自然昏睡 59.90 倍，子夜课程 59.01 倍；该子夜课程从请求到完全恢复 10.05 秒，属于原版条件计算的结果。双客户端全员睡着 58.62 倍，第二人仍在入睡时 0.99 倍、第二人醒来后 1.00 倍，断线重评后 57.78 倍。另将正在体验的实际世界只读复制到私人目录，预先声明初始睡眠状态，在正式 Runtime 中测得 60.59 倍；原目录不作为该测试的写入路径。私人副本证据位于 `target/feedback-sleep-user-world-copy-final-v3/report.json`。

试玩程序：`target/dev/debug/survivalcraft-bevy-pause-sleep-preview-v3.exe`，SHA-256：`497df7195e2d9db73527b1375ee1e5215c1ba98d1bc198dc988a6ccf8ff7a7aa`。启动入口 `./tools/play.ps1` 在这批验收后切到该独立程序；当前已开的旧游戏不被重启。尚未宣称与原版完整帧缓冲逐像素一致。

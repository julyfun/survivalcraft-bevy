# 地面动物归队接入验收（2026-11-30）

归队行为已进入正式共享 Core，采用原版的群体中心、重要度阈值、目标、卡住重试、观察方向与闲叫。单人本地服务器与 TCP 使用相同逻辑，运行中没有改写动物坐标、时钟、背包、复制结果或相机。

原版程序集仍为 Survivalcraft.exe SHA256 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`。REA 6.8.0 对 Herd、BehaviorSelector、Pathfinding、SubsystemTime、CreatureSounds、StateMachine 的 **84** 个有方法体的方法检查完整、无截断。实际调用结果与静态检查分别保存。

`tests/fixtures/herding24/reference.json.gz` 解压摘要 `d9e16e3a10b17c6fff83ea3771b90127977f82278e5ece55b630e2810391662d`。最终两次独立导出字节完全相同。41 个 Herd 模板的群名和范围与现有不可变元数据一致，无需改写既有 `src/data`。归队中心使用注册顺序单精度求和、倒数乘法、严格三维距离及健康值大于零筛选，包含自身和空群名规则。

| 检查 | 证据 |
| --- | --- |
| 原版中心查询 | 35 组，含不同高度/坐标、严格范围、死亡/负健康、异群/缺组件、空名及浮点消减的不同注册顺序，逐位相同 |
| 原版周期事件 | 256 相位、3,072 个标志，与正式周期函数一致 |
| 原版行为选择 | Walk/Look/RunAway/Chase/Herd 五路、6 种重要度、存活/死亡，共 15,552 组一致 |
| 原版 Herd.Update | 36 条、8,640 帧，10/12/16/20 米严格边界、6 米入队判断、速度/寻路预算、卡住重入、到达、中心变化、禁用及群体消失；状态、随机流、路径和观察方向逐位一致 |
| 原版闲叫输出 | 上述帧中的 32 次名字、音量、音调、声像、声音/选片随机流及相对时界一致；没有设备混音一比一声明 |
| 正式 Runtime 归队 | 4 组本地/TCP、生存/创造，距离群体中心约 24 米的牛经正常身体移动约 16 米，进入小于 10 米的范围；4 次真实 Runtime 释放租约/新建加载，随机流保留、临时状态/重要度清空后重获目标 |
| 正式 Runtime 异群 | 2 组本地/TCP，其他群不会触发归队，只有自身时重要度保持零，原有闲逛继续工作 |
| 惰性查询 | 300 个非周期 Inactive 帧不查询；周期和入队各查询一次，之后 300 个稳定 Herd 帧不查询；没有每帧遍历求中心 |
| 独立服务器 | 生存/创造各启动并真实重启，4 个进程、每次两个真实 TCP 客户端；实际移动、库存保持、保存仅随机流、重启重建目标、不重放闲叫通过 |
| 原生窗口 | 生存/创造 × 英文 DPI 1 / 中文 DPI 2，12 状态、12 张 GPU 图、12 个保存后下一快照边界；常规活动输入和普通鼠标视线观察自然归队，背包未变化 |
| 完整检查 | 282 项零失败、零忽略；严格 Clippy、格式检查通过，包含 1 米格跳跃及上一阶段挤奶/援助/实际动物伤害回归 |

原版 Default 顺序和组件哈希相位具有进程依赖。此工程沿用稳定选择/更新次序和身份哈希相位；源探针将实际组件时钟起点对齐它自己的哈希相位，只记录相对时间和实际周期标志，移除不可移植的绝对起点。原版方法没有被替换。帧探针明确声明激活、身体位置、观察角和路径反馈；完整寻路与身体移动另由正式 Runtime 和独立进程验证，不能将核对的状态轨迹冒充整套 AI/物理或画面一比一。

正式接入范围为现有完整 Walk/Look 地面脑的 **36 个模板**。41 份原版 Herd 元数据均核对；Sparrow、Duck、Piranha、Beluga、Orca 的专用移动/行为栈仍待接入。完整鸟类/水生动物、动物系统与整游戏未完成。

协议仍为 **38**，最大存档仍 **9**。Herd 在已有导航中只保存隔离随机流，旧文件缺该字段时正常初始化，临时目标等读取时重建。新课程因已有睡眠/疲劳字段仍为格式 **7**；没有激活电路记忆或 Udder 状态。原生二进制 `survivalcraft-bevy-herding-preview-v1.exe` SHA256 `24772b3b81de4262843bbcab4f826b1572a5fa8582adbc1c24e4e9bfbf7743a4`。

3,311 份既有数据、夹具和证据保持工作区原始字节；18 份全量测试重写的历史报告归档至 `target/herding-regenerated-baseline` 后恢复。日常世界与八份历史预览摘要保持。证书与细目见 `herding-baseline-preservation.json`、`herding-runtime-audit.json`。

复跑工具：`tools/export_herding_reference.ps1`、`tools/inspect_herding_reference.mjs`、`tools/verify_herding_server.py`、`tools/verify_herding_native.py`、`tools/verify_herding_cli.py`、`tools/check_herding_runtime.py`。新 `--herding-course`、`--capture-herding` 必须使用新私有目录；重新采集需先保留旧证据。规则和操作见 [归队机制](../docs/herding.zh-CN.md)。

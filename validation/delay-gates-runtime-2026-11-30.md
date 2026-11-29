# 延时门：原版时序、权威操作与编辑界面验收

本批正式实现固定延时门 145 和可调延时门 224，机制完成优先；没有将当前范围当作完整游戏或完整电路系统。

## 实现与边界

固定门直接前驱最多追溯两个，内部延时分级为 20/80/400 步，结果超过 50 步才在实际求值时刷新；导线隔开后重新按各门基础延时累加。可调参数范围为 0～255，原版界面显示 `(值 + 1) × 0.01` 秒，内部读取原值。队列到期、同一步覆盖、先应用历史再记录输入、满 300 条后丢弃新边沿但更新输入记忆等均照原代码。

公共队列仍按事件调度，稳定门不轮询。额外时序数据仅为延时门分配，普通节点只持可选指针。安装、右键旋转、正常挖掘和支撑掉落共用现有权威路径；可调掉落保留延时并清除朝向。波形历史和缓存按原版不保存，方块/物品 data 与旋转保留，重建后重新从当前输入传播。

G 编辑保持世界目标优先、严格 `<3m` 挖掘射线与身体/地形遮挡、槽位拥有权、观察值/数量及区块版本校验。普通库存改值整叠变 1 个，同值/取消不改数量，创造库存保持 9999。延时与电压共用纯参数规则和一个桌面模态适配器；滑块/加减/确定/取消保持原顺序和舍入，背包与其他面板仍阻挡穿透。

协议 **38** 新增逻辑 EditDelay，参数类型为 u8，拒绝负数、256、浮点、字符串及额外状态字段。最大保存格式仍 **7**，服务器/传输、Bevy 0.20.1 和动态链接/增量/rust-lld 配置不变。没有客户端预测修改背包/方块，初始测试场景均在 Runtime 前声明，之后仅正式输入/命令及只读观察。

## 原版执行证据

[REA 清单](delay-gates-rea-evidence.json) 107 个原方法体完整、无截断，覆盖基类时序、固定缓存、可调构造、端口/旋转/放置、编辑器及回调。原程序集 SHA-256 为 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`。

两个独立的[延时门导出](../tests/fixtures/delay-gates24/manifest.json)逐字相同，源 JSON SHA-256 `9f68df9ed8ee1caf4e7f56d9a607be84e10a8479fa29159dc86d064354e4dbb5`。两个独立的[编辑器导出](../tests/fixtures/delay-editor24/manifest.json)也相同，SHA-256 `336caad6643c3352a84d934d34f0055af2b9ee25cc8d961cf9618c3cbd876471`。生产打包只带原版模型几何，没有嵌入预期波形。

| 项目 | 数量 | 核对内容 |
| --- | ---: | --- |
| 端口 | 18,432 | 两种块、256 data、全部安装面/连接面 |
| data setter / 放置 / 旋转 | 63 / 300 / 52 | 高位保留、面向及旋转 |
| 单门历史与缓存 | 22 组 / 14,300 帧 + 40 查询 | 输出 float bits、lastStored、每条历史、300 条上限与缓存时间 |
| 完整队列线路 | 14 组 / 4,680 帧 | 一至四门直接/隔线串联、0/1/7/20/80/255 参数、调度次数/连接/地形 |
| 原版世界编辑及取消 | 24 组 / 2,400 帧 | 稳定供电后改值、旧元件排队、图重建与灯泡续算 |
| 物品编辑/取消 | 240 | 真实普通/创造库存及原回调 |
| 标签 / 加减 / 舍入 | 256 / 768 / 2,816 | 原英语格式、边界、先减后加与 ties-to-even |
| 几何与射线 | 48 姿态 / 864 顶点 / 1,152 射线 | 原模型、碰撞、UV、面透明和命中 |

对应[纯规则](delay-gates-source-rules.json)、[历史](delay-gates-source-history.json)、[完整线路](delay-gates-source-networks.json)、[几何](delay-gates-source-geometry.json)、[编辑规则](delay-editor-source-rules.json)及[编辑后续算](delay-editor-source-world.json)报告均为零差异。

单门轨迹主动逐步查询原 Simulate，不能据此宣称无轮询；完整地形线路调用原 Update，正式服务器静止统计另外证明无额外求值。编辑器使用真实原库存/原方法与 WARP 字体环境；同时按下 +/- 是声明的逻辑查询，不是物理鼠标动作证明。未声称原版整屏 framebuffer 一致。

## 正式 local / TCP / 模式验收

全量 **248 项通过、0 失败、0 忽略**，严格 Clippy 和格式检查通过，包含此前 1 米跳跃和库存/合成/战斗/模式/保存回归。

| 场景 | 数量 | 证据 |
| --- | ---: | --- |
| 线路及实际重启 | 28 | [报告](delay-gates-authority-networks.json)，直接/隔线串联、0/1/255、双方灯泡、静止求值为零、保存后实际重建 Runtime 再调参或开关 |
| 物品/方块编辑 | 4 | [报告](delay-gates-authority-editing.json)，0/1/80/255、同值堆叠、过期槽/块、跨参数与目录槽拒绝 |
| 正常操作 | 8 | [报告](delay-gates-authority-interactions.json)，四次右键旋转、挖掘、按视线重新放置、支撑掉落、可调数据保留 |
| 世界拒绝 | 16 | [报告](delay-gates-authority-rejections.json)，越距、地形、玩家遮挡与错误器件 |

全部 56 组覆盖生存/创造与本地/TCP。支撑挖掘测试瞄准元件外露部分，普通镐的射线和挖掘时序不被绕过；初版测试瞄中元件时被权威拒绝，最终用正常可见面完成，未添加测试专用规则。

最终二进制 `target/dev/debug/survivalcraft-bevy-delay-gates-preview-v1.exe`，SHA-256 `006abd536cb01a8f6312ebc1ab0b79932cac59fb6d6ce3d2bb677c85952c8876`。两种模式各两次独立服务进程和两个 TCP 客户端，实际退出/读档后重新调参/开关。见[生存](delay-gates-server-Survival.json)、[创造](delay-gates-server-Creative.json)及[五组课程参数拒绝](delay-gates-cli-rejections.json)。服务进程中均实际验证过 0 与 255 参数、保存配置/库存和无旧点击重放。

## 原生 UI 与保存边界

四次原生运行涵盖生存/创造、中英、DPI 1/2；每次 35 状态/35 图及 35 次真实 Save/后续快照边界，共 **140 状态、140 图和 140 次边界**。88 个打开的弹窗状态还检查居中、四边背景填充、滑块、按钮内部文字与值标签可见像素。来源为规范化键鼠/accumulated mouse motion，未声称硬件输入，启动后没有写 Core、相机或库存副本。

每次都操作 +/-、0/255 边界、点击轨道不跳转、拖动、取消、Escape、物品整叠/同值、世界参数255后熄灭再延迟点亮；还打开背包后编辑旧电压、取消时保持外层背包，关闭后再次确认改值，验证两种布局/范围切换和输入隔离。

| 模式 / 语言 / DPI | 状态 | 像素检查 |
| --- | --- | --- |
| 生存 / en-US / 1 | [35 状态](delay-gates-native-Survival-en-US-dpi1.json) | [结果](delay-gates-native-Survival-en-US-dpi1-check.json) |
| 生存 / zh-CN / 2 | [35 状态](delay-gates-native-Survival-zh-CN-dpi2.json) | [结果](delay-gates-native-Survival-zh-CN-dpi2-check.json) |
| 创造 / en-US / 1 | [35 状态](delay-gates-native-Creative-en-US-dpi1.json) | [结果](delay-gates-native-Creative-en-US-dpi1-check.json) |
| 创造 / zh-CN / 2 | [35 状态](delay-gates-native-Creative-zh-CN-dpi2.json) | [结果](delay-gates-native-Creative-zh-CN-dpi2-check.json) |

## 历史保持与后续

基线为 `a6e4e55`。采用上一提交后保存的工作区原始 SHA-256 清单，2,887 份已有数据/夹具/验证文件（含 CRLF）逐字节保持。18 份测试重写的历史报告先归档 `target/delay-gates-regenerated-baseline` 再恢复原字节；新的语言检查另存 [本批 i18n 报告](delay-gates-i18n-report.json)。普通存档原 SHA-256 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b` 保持，先前电压预览也未覆盖。见[保持清单](delay-gates-baseline-preservation.json)与[总审计](delay-gates-runtime-audit.json)。

下一步优先计数/存储、信号转换及其他器件。完整电路/全部编辑器、控件动画、斜面和禁用态精修、完整 UI 混音、体素光传播及移动触控仍未宣称完成；整体游戏复现持续进行。

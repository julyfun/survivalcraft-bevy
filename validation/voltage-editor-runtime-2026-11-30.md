# 电压编辑：原版执行、权威联机与原生 UI 验收

本阶段完成电池 138、开关 141、按钮 142 的物品和世界电压编辑。整体游戏与完整电路系统仍在进行，主要机制优先于音画一比一精修。

## 可玩行为与服务器边界

- G 优先处理附近可编辑世界方块，再处理拥有的手持物品。原版 10 个可编辑 ID 的优先路由已保留，本批实现其中三种电压编辑器。
- 16 档（0～15）显示 0.0～1.5V，8 档起为高电平；灯泡 8 档仅产生亮度 1/15，15 档才全亮。拖动滑块头改变档位，点击轨道不跳转；确定应用，取消/Escape 丢弃。
- 原版普通背包在改值时移除整叠再加入 1 个；同值或取消保留数量。创造库存仍为 9999。实际原程序集回调及真实库存均确认这一规则。
- 客户端只提交 `EditVoltage` 逻辑意图。服务器检查 owned slot、观察值/数量、0～15 档，世界请求重新执行挖掘射线、严格 `< 3m`、身体/地形遮挡、观察值与区块版本校验，再走普通库存/方块变更路径。
- 相比原版单机捕获旧槽位的回调，服务器额外拒绝过期请求，防止覆盖并发操作。确认世界修改时，客户端仅在数值未变的前提下刷新观察版本；之后服务器仍会重新核验。
- 编辑期间世界继续运行。弹窗阻挡移动、跳跃、挖掘、使用、丢物品、拖放及外层导航/按钮/弩拖弦输入；关闭一帧继续阻挡点击。世界切换清除草稿。稳定电路继续使用原有事件队列，不加入轮询。

协议升为 **37**。电压仍在原有 data 位中保存，最大存档格式 **7**、传输实现与开发编译加速配置保持。单人、本地接收器与 TCP 共用正式 Core；验收只在 Runtime 创建前声明初始场景，之后使用正式意图和只读观察。

## 原版证据

REA 原方法体 [清单](voltage-editor-rea-evidence.json)：227 个方法，无截断，覆盖编辑行为、嵌套回调、对话框、Slider、G 分发和邻近高亮。REA 对嵌套类型显示同名，导出器另外记录 declaring/enclosing 元数据令牌，按真实父类型区分回调；未修改 REA 检查器。

[夹具清单](../tests/fixtures/voltage-editor24/manifest.json) 的两个独立导出完全相同，源 JSON SHA-256：`7abc014950b8c9829616abc7347152287a31452d725d3a14cc12b7af278d0205`。原程序集 SHA-256 为 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`。

| 对照内容 | 数量 | 结果 |
| --- | ---: | --- |
| 真实普通/创造库存及编辑/取消回调 | 384 | 数值、数量和初始电压一致 |
| 滑块量化 | 208 | Clamp 与 ties-to-even 舍入一致 |
| 档位显示与高低标签 | 16 | 原版英文标签一致，中英 Fluent 同构 |
| 原版实际按下/拖动/松开输入 | 3 组 / 11 帧 | 活跃拖动计算一致，忽略轨道另由原生输入验收 |
| 三种器件世界编辑及取消 | 18 组 / 540 帧 | 电压 float bits、余时、调度次数、连接与方块变化一致 |

见[物品规则对照](voltage-editor-source-inventory.json)、[电路续算对照](voltage-editor-source-world.json)。源运行采用真实库存、原对话框/滑块、原电路更新和离屏 D3D11 WARP 字体环境；初始场景及下一帧地形通知由导出器声明，未声称原版物理硬件输入或原版整屏 framebuffer 一致。

## 正式运行验收

全量 **236 项、0 失败、0 忽略**，严格 `cargo clippy --all-targets -- -D warnings` 和格式检查通过，含原有 1 米跳跃及本地/TCP 回归。

[物品权威](voltage-editor-authority-items.json) 4 组、[世界/重启](voltage-editor-authority-world.json) 12 组、[越距/地形遮挡](voltage-editor-authority-rejections.json) 8 组、[玩家遮挡](voltage-editor-authority-body-occlusion.json) 4 组，共 28 组，覆盖生存/创造和本地/TCP。世界组均实际销毁并重新建立 Runtime，读取已保存档位后再编辑，验证临时图重建和库存保持；没有恢复旧点击。

两种模式各两次独立服务进程，两个正常 TCP 客户端，实际退出/重启后再调档和开关灯。最终预览为 `target/dev/debug/survivalcraft-bevy-voltage-editor-preview-v3.exe`，SHA-256 `a9320eb56125d168acc521098ef30140bf604eda93108f1d271b152d9a310897`；两份[生存](voltage-editor-server-Survival.json)/[创造](voltage-editor-server-Creative.json)报告、[课程参数拒绝](voltage-editor-cli-rejections.json)均核对该二进制。

四个原生进程分别覆盖生存/创造、中英、DPI 1/2。每组 20 个状态/20 张截图和 20 次真实 Save/后续快照边界，共 80 状态、80 图、80 次边界。48 个弹窗状态额外检查滑块、按钮内部文字、标签、居中和背景四边的实际像素；事件来源为规范化键鼠及 accumulated mouse motion，未声称物理硬件输入，也没有启动后写 Core、相机或背包副本。

| 模式 / 语言 / DPI | 记录 | 像素检查 |
| --- | --- | --- |
| 生存 / en-US / 1 | [20 状态](voltage-editor-native-Survival-en-US-dpi1.json) | [结果](voltage-editor-native-Survival-en-US-dpi1-check.json) |
| 生存 / zh-CN / 2 | [20 状态](voltage-editor-native-Survival-zh-CN-dpi2.json) | [结果](voltage-editor-native-Survival-zh-CN-dpi2-check.json) |
| 创造 / en-US / 1 | [20 状态](voltage-editor-native-Creative-en-US-dpi1.json) | [结果](voltage-editor-native-Creative-en-US-dpi1-check.json) |
| 创造 / zh-CN / 2 | [20 状态](voltage-editor-native-Creative-zh-CN-dpi2.json) | [结果](voltage-editor-native-Creative-zh-CN-dpi2-check.json) |

初版原生检查发现背景尺寸复用错误，随后发现 Bevy 默认 Auto 保留图片宽高比；最终使用逻辑尺寸和显式 Stretch。未变文字/布局不再逐帧重建，隐藏弹窗跳过更新。早期 v1/v2 二进制及截图/报告保留在 target 原型归档，最终证据另采。

## 保存、历史证据与剩余范围

以 `4f225dd` 为冻结基线：2,782 个既有数据/夹具/验收文件的仓库内容身份保持；嵌入数据与源夹具按原始字节核对，451 份历史验证文件保留其既有 CRLF，与仓库 LF blob 仅行尾不同，并另存[原始字节指纹](voltage-editor-line-ending-audit.json)。全量测试重写的 17 份旧报告先归档到 `target/voltage-editor-regenerated-baseline`，再恢复历史原字节；当前 i18n 检查另存本阶段命名的报告。普通存档 SHA-256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。旧电路和六门预览二进制校验不变。总审计见[运行审计](voltage-editor-runtime-audit.json)与[历史保持清单](voltage-editor-baseline-preservation.json)。

本阶段不宣称整个游戏、全部电路、所有编辑器、弹窗动画或完整音画一比一完成。背景复用原皮肤并缩放，滑块的完整原版斜面和 UI 混音仍可后续精修；体素光传播、远期移动 UI/触控继续后移。下一步优先延时/计数/存储器件等可玩机制。

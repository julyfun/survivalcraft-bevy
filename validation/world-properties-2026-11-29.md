# 世界属性、独立库存与模式事务

正式世界列表的 `…` 打开世界属性，可编辑原版名称和六种模式，应用前离开会确认放弃修改。原为残酷的世界禁用模式选择，后端也拒绝改变其模式；名称仍可修改。新消息和英语单复数通过 Fluent 管理，不向物品、规则或存档写译文。原生中英流程各十五张 GPU 截图均已逐张检查，未见文本溢出、确认框遮挡或切换后的旧库存残留。

模式修改由 `authority::edit` 执行，界面后台适配器只提交规则草稿。读取和应用均获取同一个 `WorldLock`，正在运行的世界不能被编辑；草稿保存私有原始文件修订，应用时重新读取和完整校验，外部变化拒绝覆盖。地形、种子、随机流、玩家身份和其他持久状态保留；不通过界面或验收驱动写 Core。输入、窗口、Fluent、GPU 留在客户端，领域/存档没有设备依赖；移动 UI/触控没有实现。

原版男女模板均同时具有普通与创造库存。此前只有活动库存，本次为 Actor 增加私有备用库存，两个组件的格子、选中格和创造分类/页分别保留。只有创造模式选择创造库存，其他五种选择普通库存；首次进入另一类库存使用该组件默认值，不复制生存物品。只有含备用库存时升为格式 6，旧 2/3/4/5 可读，格式 6 的备用库存必须有效且与活动类型相反。备用库存不发给客户端，也不改协议 32。离开创造后的飞行由下一次实际运动更新取消，按原版 Locomotion 的规则处理。

原版 `ComponentMiner.Load`、两套库存实际 `Load/Save` 和十二次成对 ValuesDictionary 往返已在未修改的 2.4.40.8 程序集执行；另有六个受控 NPC 分支，全部选择普通库存。两次独立导出逐字节相同，夹具及 SHA 固定在 `tests/fixtures/inventorymodes24`。提供的项目/子系统引用和显式空 AirBlock 创造注册表仅隔离组件持久化；完整创造目录另有 creative24 门禁。这不等于原版世界文件 IO、完整实体启动或 NPC 库存已在当前游戏中实现。REA 检查九个类型，208 个方法完整，无截断或缺失。

源 `WorldsManager.ChangeWorld` 先保存修改后的 GameInfo，再于进入 Adventure 时建立快照，模式不变保留、离开删除；GameLoading/GameManager 从快照恢复原始 Project 设置。本次按该静态 CIL 语义移植：同 Adventure 改名/复活选项不刷新基线，重新开始恢复基线名称、选项、库存和年龄。原版文件层仍受无程序包身份限制，不能将这部分称为源文件执行通过。切入普通生存类模式同时恢复源要求的生存机制、正常时间/天气等设置。

主档和 Adventure 快照通过一个原子写入的操作日志协调。日志含前后修订和快照动作，重试只接受精确前/后状态；进入时先写基线，再替换主档，离开时先替换主档再删基线，最后删除日志。库加载和专用服务器在租约内、Core 打开前恢复事务。故障测试在快照目标处放置目录，使写入失败并留下日志；外部变化被拒绝且字节保留，恢复原字节并解除故障后正常读档完成事务。此证据覆盖进程/文件故障及幂等恢复，不声称已实测断电持久性。

新增六项测试覆盖源双库存对照、同名/改名与所有状态保留、独立库存往返、非创造飞行取消、非法/陈旧草稿、残酷锁定、实际 LocalHost 占用、Adventure 基线重启和事务故障恢复。最终全量 **166 passed、0 failed、0 ignored**（含一米跳跃、四遍地形），all-target 严格 Clippy 通过。全量复跑生成的旧阶段报告归档到 `target/world-properties-rerun-reports`，仓库历史报告保持原样。

原生验收使用正常 picking WindowEvent、KeyboardInput、Ctrl+A 和 Escape 状态，经过默认菜单创建世界，再走实际世界属性、应用、读取和退出保存。未写 Session、Client、Browser、背包、相机或 Core；截图是 GPU 实际读回，断言非黑与入场地表像素。中英各十五图包含初始库存、放弃确认/继续编辑、模式列表、创造空库存、生存鱼恢复、Adventure 改名与残酷锁定，见 [英文检查](world-properties-native-en-US-check.json)及[中文检查](world-properties-native-zh-CN-check.json)。这是程序内普通事件验收，不是物理键鼠或原版整屏像素等同声明。

五份实际 UI 保存的私有副本经过 **10 次独立服务器启动/重启、5 次重复进程拒绝**；每次两个真实 TCP 客户端，包括凭证重连和所有者身份恢复，格式 5/6、两套库存、名称/模式及 Adventure 快照保留。备用库存未暴露于 wire，原生阶段文件未被进程验收改动。原生与独立服务器共用二进制 SHA256 `5a913d6b6ca6d26d98ea2f37417948ab6889c0dc24e4358ba7b2325865d6acf4`，未覆盖普通游戏 exe。[独立进程报告](world-properties-server.json)。

`tools/check_world_properties.py` 固定历史 1,011 份源夹具/数据不变，协议/Wire 与 Cargo/Bevy 加速配置未改。普通用户存档 SHA256 保持 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。完整清单见 [summary](world-properties-summary.json)与[架构门禁](world-properties-architecture.json)。复跑入口是 `tools/export_inventory_modes_reference.ps1`、`tools/inspect_world_properties_reference.mjs`、`tools/verify_world_properties_native.py` 和 `tools/verify_world_properties_server.py`；全量和 Clippy 日志在 `target/world-properties-full-tests.log`、`target/world-edit-clippy.log`。

边界：当前正式模式切换面向普通大陆。Flat 转生存需要同时还原生成器且保留已生成地形，尚未开放；导入世界的 Adventure 地形快照目录替换需单独事务，相关切换拒绝。含未迁移 overflow 的旧库存要求先正常开档/保存，避免丢失未序列化的遗留物品。玩家配置、完整世界选项、导入/导出/删除/上传界面、入场 intro、睡眠与其余背包/合成主要交互仍继续。整个复现目标保持进行中。

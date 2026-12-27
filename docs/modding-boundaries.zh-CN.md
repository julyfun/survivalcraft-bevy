# 编译期插件边界

## 装配与依赖

根包在 `src/plugins.rs` 按 Cargo feature 选择下游插件 crate。插件 crate 可依赖上游基础 crate 的公开接口，仅允许根包依赖插件 crate，反向与横向依赖禁止。客户端依赖由插件的 `client` feature 单独启用，独立服务器只装配权威逻辑。

进程注册世界选项和权威安装函数。每次创建或重新打开世界，安装函数都在新的模拟世界中运行。活动状态归当前世界所有，退出或切换世界时释放。

## 世界配置与同步

- 世界布尔选项使用稳定 ID 和能力版本，Fluent 只负责显示。建档时应用已安装插件的新世界默认值。读档时缺失的选项视为关闭，编辑时保留未知配置。
- 服务器按世界实际启用的能力校验连接。客户端发送动作意图，权威端检查玩家状态、权限和世界开关，再决定执行结果。
- 临时扩展快照按 ID 组织，变更时整份替换。加入或重连时补发活动状态，清空时撤销旧副本。快照不进入世界存档。

## 客户端动作与键位

- 客户端先载入 `Options`，再安装插件。插件用 `ActionSpec` 声明全局唯一、带命名空间的稳定动作 ID、Fluent 标签键、上下文和默认键位。通过 `Options.keybindings.register` 注册后，`Keybindings::actions` 可枚举动作，`keys` 返回当前生效键位。
- 创造菜单动作使用 `Context::Creative`，只调用一次 `MoreMenu::register`，由菜单同时注册键位。快捷键与按钮共用可见性、弹窗检查和意图分发。动作 ID 用于本地改键，`Intent::ExtensionCommand` 使用世界选项 ID。
- `Options::set_keys` 保存玩家覆盖，`reset_keys` 恢复默认。缺少覆盖时采用默认键位，空列表表示解绑。保留未安装插件的覆盖项。

## 权威模拟

`sc_sim::simulation::tick::add_substep_systems` 将系统放在世界处理之后、角色处理之前。暂停时不运行子步，单个网络 tick 可能包含多个模拟子步。模拟计时使用 `Frame.dt`，网络时间使用 `Frame.tick`。

`sc_sim::simulation::inventories::ContainerPorts` 供权威系统访问已加载的放置容器。用 `target` 取得位置与代次，每次访问用 `open` 重新验证。端口使用容器内部槽号，材料、燃料和产物遵循容器规则。写入整叠成功或拒绝，取出以返回的实际数量为准。端口不提供跨容器原子搬运。玩家操作仍通过原有交互事务。

运行时加载第三方代码、内容 ID 映射与权限隔离见 [运行时 Mod](runtime-mods.zh-CN.md)。

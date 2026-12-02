# 独立服务器首访创建世界：2026-12-03

## 实现与权威边界

- 空服只启动无窗口 Bevy ServerApp 和监听端口；首个合法 Hello 获得连接级创建权，其他连接等待。取消、断线和心跳超时后按 Hello 顺序接手，迟发 Hello 的早期空连接不能夺权。
- 复用现有名称、种子、模式、世界选项界面。客户端仅提交 Settings；服务器校验权限和支持范围、固定保存位置、生成并原子保存后，保留监听端口与连接转交原有 Runtime。交接时尚未发送 Hello 的连接也保留。
- 已有存档直接加载；损坏存档拒绝启动；未建世界时退出不创建世界文件。保存锁从启动、创建到运行持续持有，不存在先释放再抢锁的间隙。创建者不会成为 local_owner 或调试管理员。
- 配置心跳允许编辑超过十秒。创建者和等待者在提交／提交完成边界取消时都发送 Goodbye 并在后台收尾握手，已接受的角色凭证先写入本地再离开。
- 远程创建使用独立 CreateServer 请求类型；即使连接失败恰好发生在点击创建同一帧，也不能回落到本地 Library.create。取消和失败不生成客户端世界存档。
- 协议 **48**；不新增保存格式，沿用版本 2..15。没有增加服务端存档列表、在线换世界、管理账号或首次创建口令。

## 回归结果

- Windows：`target/server-setup-tests-final.log`，**459 通过，0 失败，0 忽略**；`--include-ignored --test-threads=6`。
- Apple M4 macOS：外置盘项目的 `target/macos/world-setup-tests-final.log`，**454 通过，0 失败，0 忽略**；`--include-ignored --test-threads=4`。差额为 Windows 专属测试。
- 两端严格 Clippy `--all-targets -- -D warnings` 与动态链接开发构建通过。Windows 日志后缀 `final3`，Mac 日志为 `target/macos/world-setup-{clippy,build}-final3.log`。
- 原有时间控制测试在 Mac 暴露保存回执竞态：Snapshot 可以先于 Saved 被读取，追逐持续递增的最新 tick 会超时。改为固定本次请求的最早保存 tick，并额外检查落盘角色确认序号，保留真实读档和日历偏移断言；最终两端全量回归均通过。

## 实际进程与图形验收

`tools/verify_server_setup_native.py` 使用独立服务端进程和正常原生客户端，通过普通 picking／键盘文本事件复用创建表单；没有写入运行中的 Core、Session、相机或角色状态，不声称使用物理键鼠。

中英文各验证等待、创建和实际重启后重连，共 **6 组／18 张截图**。检查共享服务器存档中的名称、种子、模式、友伤设置和单一角色，重启后继续复用同一客户端凭证；客户端本地世界列表为空。额外实际运行空服正常退出和损坏存档拒绝启动两条命令行路径。最终报告位于 `target/server-setup-native-v2/report.json`。

原有加入服务器的非法地址、失败重试、取消、Esc 和返回本地列表回归在 `target/server-entry-regression-v2/report.json`，**2 种语言／12 张截图**通过。第一轮截图复查发现 Create 按钮被忙碌状态刷新改成灰色，已恢复共享绿色主按钮样式；最终原生复验使用修正后的运行程序。

- Windows 最终运行程序 SHA-256：`00e418b65584a0df03092328379ff6ae8b6fb677bf0fcf6a185f5978cf6dbce0`。
- macOS 最终运行程序 SHA-256：`979d7417767c29298aab9a3477e1299096bdee7d92aed206d5b2a3452e924cfe`。

Mac 本批只执行无窗口测试、Clippy 和构建，未自动打开用户的图形客户端；不把此前的 Metal 截图算作本批新界面的图形验收。本地原有服务器和用户世界没有被换成空服。所有生成报告、图片、传输压缩包和源文件备份留在忽略目录或 Mac 外置盘 bootstrap 目录；不提交 Git，用户维护的 users.md 不修改。

## 启动

见[首次创建说明](../docs/server-world-setup.zh-CN.md)。首次体验使用新的服务器保存目录；同目录重启会加载已有世界。协议升级后需要重启两端进程，旧进程不会因源码同步自动升级。

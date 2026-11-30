# 创造模式时间控制

右上角使用原版 Atlas 中 68×64 的时间按钮及按下贴图。第一人称游玩时按住 Alt 释放鼠标后点击，也可使用原版 T 键；交互通过独立桌面适配模块发出 CycleTime 意图，客户端不写时间或存档。按住 Alt 时屏蔽视角、移动、挖掘等游玩输入，世界模拟继续正常运行。

服务器按精确的 Creative 模式检查权限，复用通用死亡、睡眠和指令序列检查。按照当前季节的清晨、正午、黄昏、午夜中点，选择向前距离最短的一项，仅增加 TimeOfDayOffset；不会同时快进世界模拟、烹饪或季节。只在创造模式、动态时间、正常游戏或背包界面显示按钮。固定时段、菜单和遮挡交互的对话框不接受按钮或键盘请求。提示信息进入现有中英文 Fluent 和消息队列。

原版 ComponentGui.HandleInput/UpdateWidgets、SubsystemTimeOfDay 和 IntervalUtils 经 REA 检查；实际原版 Load/getters、Interval 和 MathUtils.Min 执行导出覆盖四个季节、不同偏移以及中点前后边界，共 120 个样本。两次独立导出 SHA-256 均为 92f282d3c5c42de67a2e9b3ffbfb8ee0f7b2ae2ee967881a16a21bf9ee3524d2。辅助导出器复述按钮的分支优先级，此处不声称执行过原版物理 GUI 点击。小型样本以明文 JSON 管理；压缩导出只留本地 target。

新增测试覆盖实际 Activate 观察器和 T 键排队、同帧去重、无客户端时间写入、Alt 不误挖掘、六模式权限、本地队列和真实 TCP、两副本时间偏移一致、活跃模拟不跳时，以及经 Save 指令确认后实际重新打开存档。全量 349 项测试零失败、零忽略，严格 Clippy 检查通过。增加意图和通知后协议为 41，服务器和客户端必须配套；存档格式 13 保持。

复现命令：cargo test-dev time_controls -- --nocapture；cargo test-dev -- --include-ignored；cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings。原版导出脚本为 tools/export_time_controls_reference.ps1，REA 脚本为 tools/inspect_time_controls_reference.mjs。生成的机器报告与截图按照本目录 README 的约定留在本地。

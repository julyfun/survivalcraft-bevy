# 背包表现与国际化管理

当前阶段优先推进背包、合成台等 UI，服务器权威边界不变。英文 UI 引入实际原版 Pericles 位图字体、圆角 bevel 绘制队列，以及拆分标签、拖动图标/名称/数量和可接受目标环。渲染时隐藏正在拖动的源数量；实际移动仍只提交带已观察槽位的原有 Intent，由 Core 检查和执行。修复隐藏面板的重叠槽位参与命中检测的问题，原有 2× DPI 批量窗口事件到权威转移的测试加入重叠隐藏槽位，保持原来的结果断言。

## 原版对照

实际未修改字体读取器、FontBatch2D、BevelledRectangleWidget 和 FlatBatch2D 队列导出：2 套字体、190 个字形、714 个文本/缩放/锚点样本、13,272 个字体顶点，最大误差 0。五个原始绘制资产包含面板、普通槽、工具栏槽、燃料格栅和目标环/盘。三份原始导出文件（含 gzip）独立重复采集逐字节一致；REA 未修改检查器提供 37 个方法、两个模块的无截断静态锚点。

原版 alpha 数据逐字节重导入通过，241,236 像素保持；Bevy 图片会对原版白色预乘 alpha 做适配。Bevel 队列采用四样本光栅化后导入 Bevy UI，边缘 AA 是明确的渲染适配。顶点和字体度量一致不能表述成整屏像素一致。

## i18n

使用 Fluent 0.16、fluent-syntax 0.12、unic-langid 0.9.6。21 个 UI 键在两个语言目录完整对齐，变量契约校验；源物品目录包含 1596 个稳定 packed-value 键，中文先覆盖 17 个常用项，未翻译项逐条回退英语。全量原版名称验证曾捕获颜色位被当作磨损清零的错误，现只对可损坏物品清除磨损，保留颜色和变体；受损/带光照工具名称另有验证。

英文保留原版位图，Unicode 文本使用有 OFL 许可证、固定上游提交和 SHA-256 的 Noto Sans SC。资源校验确认中文目录 147 个非 ASCII 字符都存在字形。默认英语，`--locale` 临时覆盖；设置页 L 切换并原子保存独立的客户端偏好。服务端在构造客户端 i18n/加载字体之前进入无窗口路径，语言不进入世界存档、规则和协议。

开发与翻译约定、语言匹配、字体范围和统一检查入口见 [i18n 管理](../docs/i18n.zh-CN.md)。

## 验收

最终配置启用 `complex_script_segmentation`，完整 **137 项测试（0 ignored）**、严格 Clippy 和 `tools/verify_i18n.ps1` 门禁通过。完整测试含 37 个 acceptance 测试及原有 2× DPI 窗口事件到权威背包转移验证；最终命令和结果在 `inventory-i18n-tests-report.json` / `.log`。测试重写的 12 份旧权威报告集中留存为 `inventory-i18n-authority-reports.json`，原阶段文件恢复原样。

`--capture-i18n-ui --crafting-course --save-dir target/i18n-native-b` 在隐藏私有窗口回放英语背包 → 中文背包 → 中文设置 → 中文帮助 → 英语设置 → 英语背包。它只操纵客户端页面和测试输入，设置页 L 经过生产 input；没有服务端/背包写入，也不写普通语言偏好。六张真实 GPU 截图已查看。首张英文快照仍处于地形/3D 图标异步加载期；语言测试只比较文案、字体、布局和背包数据，不将该帧当作世界或图标加载完成的证据。中文帮助宽 734px、高 44px，字体字形正常；英文普通 Text 恢复先前字体，位图标题恢复原尺寸，六个快照背包完全一致。初轮日志发现 ICU 缺复杂文字分词模型，启用 Bevy 对应功能后错误为零。见 `i18n-native-report.json` / `i18n-native-check-report.json`；不冒称物理鼠标/键盘验收。

`python tools/verify_inventory_ui_server.py --binary target/dev/debug/survivalcraft-bevy-inventory-preview.exe` 对独立生产服务器运行原有背包、合成和熔炉 TCP 断言，服务器都自然退出。覆盖整栈/单件/交换、拒绝过期请求、掉落、随身批量合成、普通 Input 打开工作台、共享结果消耗、炼铁和烧玻璃、点燃方块身份及实际存档。三个旧探针的 Hello 曾写死版本 13，本阶段仅改为读取 VERSION 并更新报告字段，保留原来的规则断言；真实握手为 **27**。见 `inventory-ui-*-server-probe.json`。

相对父提交 c025c60，authority/server/wire/protocol/client/player/craft/inventory/item_damage/save 十个文件完全未改，976 份旧夹具/数据不变；见 `inventory-presentation-architecture-report.json`。普通大陆仍为原有窗口，年龄 17764.606485772543、156 条编辑，当前阶段没有重启或注入该世界；新版本渲染使用独立测试二进制与私有课程。

## 边界

本阶段不代表背包/容器/UI 完整 1:1：原版生存工具栏 7 槽、完整容器 UI/操作反馈、统一响应式缩放、完整生存覆盖层、全部模式和世界列表仍需继续。当前不是完整中文翻译；旧服务器通知、死亡/生存文案、创造分类仍待迁移为稳定原因码/参数或文案键，RTL 和更多语言布局未验收。进行中的模式基础保留在 `WIP authoritative modes foundation before inventory UI priority` stash，避免混入当前 UI 提交。

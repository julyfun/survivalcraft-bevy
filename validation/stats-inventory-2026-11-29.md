# 状态页快捷栏与共用库存手势

C 身体面板进入生理状态页后，快捷栏现在支持原有全量/单件拖动、长按拆分、拆分点选、拖到世界、Q 丢弃及相应浮层。移除了原先仅选中的独立 Activate 处理，统一走普通库存输入与既有 InventoryMove/CreativeMove/WorldDrop。Core、传输、协议 34、最大存档格式 7、依赖和编译加速配置均未改；移动 UI/触控仍为远期。

## 原版执行与行为

`export_stats_inventory_reference.ps1` 实际执行 InventorySlotWidget.Update、DragHostWidget.Update/DragDrop、命中测试、ComponentInput 拆分来源、DialogsManager 覆盖层和 ComponentGui 模态面板 setter。原版 VitalStatsWidget 挂在受控 Canvas 中，普通和创造各十五帧，共三十帧。两次独立导出 JSON/gzip/manifest 逐字节一致，解压 SHA256 为 `c2bcd8252bf1921200e46b6d1b2534b7849df392e113e939609630273a0d3384`；REA 432 个完整方法、零截断。

源探针显式供应规范化 WidgetInput、视图玩家/拖动容器缓存依赖、空物品处理行为并关闭声音。原 GameWidget 构造和完整帧调度没有执行；拖动 10、长按 0.5 的默认配置来自检查过的 SettingsManager.Initialize CIL，显式设置而未执行其文件 IO。不能把此探针称为原版原始鼠标后端或整屏 GPU 对照。

本轮按源补齐以下规则：

- 状态页只暴露快捷栏；右键/Shift 不向隐藏的随身制作、服装或创造目录转移。
- 帮助弹窗阻挡库存操作并保留拆分来源；切换整个面板清除拆分。弹窗期间仍记住指针位置，关闭后无需先移动鼠标。
- 拆分到不兼容物品时不移动物品，仍可选中目标快捷栏；已知空操作不发转移请求，不产生服务器拒绝提示。客户端只读已收到的槽位，真实转移与选择继续由服务器处理。
- 移除独立点击观察者，避免拖动结束后再次改变选择；浮层、拖走后的图标/数量、拆分标记共用原输入层。拖动门限按 UI 根缩放计算，恰好到门限不拖动，再移动才拖动。

## 验收

全量 `cargo test-dev -- --include-ignored`：**190 通过，零失败、零忽略**；严格全目标 Clippy 和格式检查通过。新增八组实际 WindowEvent→共用输入→生产 Client.receive/player.move_player/send_input→线程 ServerApp，覆盖普通/创造、本地/TCP、DPI 1/2。共 120 次源状态比较，槽位、选中项、拆分来源零差异；每步服务端保存也验证选择，隐藏制作始终不变。测试没有在 Runtime 后写 Core 或库存副本；额外检查陈旧隐藏命中盒、缩放门限和弹窗后的无移动点击。

四次私有原生进程覆盖英文/中文与生存/创造，中文采用 DPI 2。每组十五个源帧及额外返回、拖到世界、Q、Save，另抓四种拖动浮层，共 **88 张 GPU 截图**，已逐张检查。槽位、拆分、显示数量、保存后掉落的木头/石头与源/正式存档一致；中文名称和帮助文字可见。只有场景初值在 Runtime 前准备，后续发送普通键盘适配及 WindowEvent，未修改 Core、Session 库存或相机。不是物理键鼠操作证据，也未比较原版完整 framebuffer。

二进制 SHA256：`794ea4642619001cee21a79ecb08720d332e5aadbb28d639c10f37699670e328`。保留上一阶段二进制副本 `target/dev/debug/survivalcraft-bevy-inventory-panel-baseline.exe`（SHA256 `5c8f6616cb24f59d5c0b840e947cc3283f6e085f91c8d583026468fd9e79527f`）；构建复用既有 dev 增量目录。

2,252 份既有夹具、嵌入数据与 validation 证据保持：二进制/源夹具按原字节，文本按仓库 Git 换行规范核对。普通大陆存档 SHA256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。机器记录见 `stats-inventory-window-event-report.json`、`stats-inventory-rea-evidence.json`、四份 `stats-inventory-native-*-check.json` 和 `stats-inventory-audit.json`。

## 边界与后续

一次并发全量运行的旧退出保存测试遇到 Windows 临时文件 persist AccessDenied（OS error 5）；相同保存实现的十二次独立单项和最新全量 190 项复核通过。没有据此声称修复或确定原因，详情见 `stats-inventory-save-recheck.json`；后续优先补可诊断的原子保存占用复现与恢复。一次中文课程首三张图的地形仍在预热，后续恢复；这些帧只作为库存 UI 证据，不是世界加载绘制就绪证据，CLI 课程的 GPU 暖场须另补。

原版 RawMouse 后端、完整库存/HUD、所有特殊点击边界、服装量条/预览、创造目录余下样式等仍未整体复现。下一步继续主要机制与库存/合成剩余交互，并处理上述实际验收发现；整游戏目标保持进行。

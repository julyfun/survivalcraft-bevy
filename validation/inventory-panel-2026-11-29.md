# 六种库存面板的原版背景

本阶段修复普通背包、随身制作、工作台、熔炉、箱子的错误透视背景，并把创造背包和衣物的矩形近似边框替换为原版圆角/斜面队列。只修改客户端表现和源导出工具；Core、Input/Intent、传输、存档、i18n 及桌面输入规则保持。移动 UI/触控仍为远期。

## 根因和源执行

旧 `export_inventory_presentation_reference.ps1` 使用 `$case.clear` 查询可选哈希表键。`panel` 没有该键，PowerShell 返回 Hashtable.Clear 方法，条件却成立，错误调用 CenterColor=透明。旧光栅中心实际为 RGBA 0/0/0/32，包含原版黑色阴影，不能描述为最终像素全透明。

工具已改为检查 ContainsKey 和显式索引，默认导到 target，取消直接写入已冻结资产。重新执行修复后的工具，面板与新源结果相同，另外四个槽位/拖动形状保持原样。既有 `inventory-presentation24` 和 `inventory-skin24.json` 按历史保留。

新 `export_inventory_panel_reference.ps1` 分别读取包内 FullInventoryWidget、CraftingTableWidget、FurnaceWidget、ChestWidget、ClothingWidget、CreativeInventoryWidget 的背景 XML 节点，执行原版 LoadContents、Measure、Arrange、Draw。六套均为 614×382、默认 CenterColor 181/172/154/255、BevelSize=3、DirectionalLight=.4；各 360 顶点/588 索引，共 2,160 顶点/3,528 索引完全相同，内部实际绘制为 RGB 108/103/92。两次独立进程的 JSON/gzip/manifest/shapes 逐字节相同。

夹具解压 SHA256：`bfc9f0a08f9763bbc9e15499d711a5d1e63f13db496ab1fc75fadd6746528fe3`。REA 125 个完整方法覆盖 XML 加载、默认参数、布局和斜面绘制。这里是实际原版背景节点与绘制队列执行，没有宣称完整原版界面构造或整屏 framebuffer 比较。

## 验收

- 新回归逐字段检查六节点与生产数据、内部不透明像素及历史错误光栅结果；全量 189 项零失败/零忽略，严格全目标 Clippy 与格式检查通过。
- 复用既有普通键盘/WindowEvent→UI→ClientIo→Core 回放，七种物品上下文（背包、创造、随身制作、衣物、工作台、熔炉、箱子）加背包 DPI=2，共八次私有原生进程、24 张 GPU 图。所有过程继续通过正常拖到世界、物品数量/最外层/制作批次、服务器保存检查。不是物理键鼠操作证据。
- 每张图在控制区域下方的背景取样，RGB 对源色最大误差不超过 1；原生画面另逐张检查。回放旧工具的报告临时输出在复制为本阶段新证据后还原；历史图片名称和字节保持。
- 原版旧源夹具/数据和既有图片逐字节核对，既有文本报告按仓库 Git 换行规范核对；权威和传输文件未改，协议仍 34、最大存档格式仍 7，普通大陆存档 SHA256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。

详细机器记录：`inventory-panel-source-report.json`、`inventory-panel-rea-evidence.json`、`inventory-panel-native-report.json`、`inventory-panel-audit.json`。该修复只对齐背景，完整创造目录字体/按钮、库存交互和整屏布局仍须继续；下一步优先生理页快捷栏拖动/拆分及背包/合成剩余交互。

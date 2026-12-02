# 性能栏像素字体清晰度

用户反馈右上角 FPS 字模糊。核对原版 2.4.40.8 的 `PerformanceManager.Draw`：使用嵌入的 `BitmapFont.DebugFont`、PointClamp 采样，物理缩放为 `Round(Clamp(RootWidget.GlobalScale, 1, 4))`。`Engine.MathUtils.Round` 调用 .NET `Math.Round`，中点取偶。

现有字形和最近点采样正确，但性能栏跟随整个 UI 做了小数倍缩放，遗漏了原版单独取整的规则。默认 UI 比例 0.7 时，1180×720 的物理缩放约 0.972，1920×1080 约 1.581；原版应分别取 1 和 2 倍。DebugFont 高度为 11 源像素，1080p 应使用 22 像素的字形，而非约 17 像素。

第一轮 GPU 逐像素检查另发现 `T` 的横笔缺少三个实心像素。UV 还原的图块宽度为 7.999996；Bevy 0.20.1 的 `update_image_content_size_system` 用 `rect.size().as_uvec2()` 截断为 7，默认 Auto 图像又以此比例缩放，导致实际绘制宽度小于节点宽度。现在只对 DebugFont 的图块边界恢复整数 texel，保留其他字体的既有绘制规则。失败记录留在 `target/performance-pixels-native-v1.log`，没有放宽像素断言。

修复仅影响性能栏：在根 UI 布局更新后，读取 UI 比例和窗口 DPI，补偿根缩放，确保每个原始字体像素对应整数个物理像素。窗口缩放、系统 DPI 或 UI 比例改变时重新计算，不受性能数值每 0.25 秒刷新一次的节流影响。普通文字布局、性能指标来源、显示开关、无黑底／无阴影规则保持。

没有修改任何字体／图集数据，没有新增运行时 JSON，没有改变服务器、协议 47 或最大存档格式 15。

`--capture-performance` 是仅用于验收的独立私有世界课程，要求全新 `--save-dir`，拒绝已有存档及连接参数。运行中只修改窗口尺寸，发送普通 active Input；不修改世界或镜头。依次从 1180×720 放大到 1920×1080，再缩回 1180×720，读取实际 UI 字形矩形、物理位置和 GPU 截图。

`tools/verify_performance_pixels_native.py` 对中文／英文、DPI 1／1.25／1.5／2、UI 比例 0.5／0.7／1 交叉验收。检查实际字形矩形为源图整数倍、边界在整数物理像素、使用最近点采样；将原始 DebugFont alpha 展开并放大，逐个确认应为实心白色的字形像素在实际 GPU 图像中仍为白色。不是只检查配置值，也不宣称已进行原版整帧像素对比。截图、JSON 和可执行文件仅保留在忽略目录。

最终全量 `cargo test-dev -j 6 -- --include-ignored --test-threads 6`：**440 passed，0 failed，0 ignored**，106.32 秒；日志 `target/performance-pixels-full-tests-final.log`。包含最后的字形图块边界修复。严格 Clippy（all targets，`-D warnings`）及格式检查通过，日志 `target/performance-pixels-clippy-final.log`。

最终原生专项全部通过，详细结果 `target/performance-pixels-native-v3/report.json`：

| 语言 | DPI | UI 比例 | 截图数 | 原始实心字形像素检查次数 |
| --- | --- | --- | --- | --- |
| 中文 | 1 | 0.7 | 3 | 5,137 |
| 英文 | 1.25 | 0.7 | 3 | 5,185 |
| 中文 | 1.5 | 1 | 3 | 5,147 |
| 英文 | 2 | 0.5 | 3 | 2,582 |

合计四个原生 GPU 客户端、12 张截图、18,051 次字形像素检查。每组均完成 1180→1920→1180 的窗口尺寸往返，原始笔画像素完整，仍无背景和阴影。普通 UI 及世界随原有根布局缩放，性能栏独立保持原版物理像素倍率。

二进制 SHA-256：`6a16fe456305d2fbe3487570f4b9b0152ed8fba64cde43da2750fe0111c35b2c`。默认启动入口的开发可执行文件与验收副本哈希相同；构建日志 `target/performance-pixels-build-v3.log`。没有在 GPU 验收期间编译或运行全量测试，没有停止用户进程。

保护审计通过：1,142 份既有运行数据／夹具、19 个旧运行文件及 `users.md`、原用户存档和旧活动预览保持不变。

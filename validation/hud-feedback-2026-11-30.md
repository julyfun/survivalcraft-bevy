# 拾取与游戏 HUD 反馈验收

本批处理拾取后快捷栏没有物品、快捷栏上方的爱心与饱食度、左上角背包／随身合成入口。用户维护的 users.md 未修改。体验入口仍为 `./tools/play.ps1`，固定预览为 hud-feedback-preview-v1，旧窗口和旧程序保留；保存退出旧窗口后再次运行即可体验新版。

自动拾取仅遍历 26 个实际存储槽位，匹配堆叠优先、随后空槽；忽略被窗口布局隐藏的快捷槽，实际背包满时留下掉落物，零数量取得不修改槽位。掉落物扣除实际取得数量。创造目录仍保留原有拖出、拖入丢弃行为，未改动物品目录操作。

这是按本次用户反馈对创造模式自动拾取所做的明确调整。直接执行原版 2.4.40.8 ComponentCreativeInventory.Load 与 ComponentInventoryBase.AcquireItems，给予橡木 3 个时，返回剩余 0，但实际槽 0 的值与数量均为 0，原版也会吸入虚拟目录。本次选择可见的实际存储行为，不声称此处与原版完全一致。原始程序 SHA-256 为 74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71，本地结果为 target/pickup-original-v1/result.json。

HUD 使用原版 Atlas.txt 的 HealthBar、FoodBar 和 InventoryButton／InventoryButton_Pressed 区域。每条 10 个 15×16 图标，使用原版负间距及半格显示；REA 中 ValueBarWidget.Draw 无指令截断，按原版 Ceiling 量化半格，正常爱心颜色取 ComponentGui.UpdateWidgets 的 224/24/0，食物颜色取 GameWidget.xml 的 150/170/190。本批按反馈在创造模式也显示状态条；疾病、寒冷的特殊心形颜色与受伤闪烁仍待补齐，不声称完整 HUD 像素一致。

左上角按钮复用既有 E 键背包路径：生存模式是实际背包和 2×2 随身合成，创造模式为原有物品目录，再次点击关闭。桌面端按住 Alt 释放鼠标，移动、视角与挖掘同时暂停，世界继续运行。显示、桌面输入和权威存储保持分离，未增加客户端改 Core 或背包副本的捷径；翻译分别放在中英文 Fluent 文件，移动端可复用逻辑入口而另写触控适配。

专项测试验证创造模式取得、满包保留、隐藏槽位和序列化；实际本地／TCP Runtime 在生存／创造四组组合中完成拾取、同步、保存及重新读取。原生窗口验收通过普通 KeyboardInput 和鼠标 picking 打开／关闭背包：中文创造 DPI 1、中文生存 DPI 1、英文生存 DPI 2，三进程均退出 0，共 9 张截图。已目检快捷栏实际橡木图标、爱心／食物条和中文 2×2 随身合成面板；不是物理鼠标输入或原版整帧对比。

最终格式、严格全目标 Clippy 和客户端构建通过，显式启用素材用例的全量 **382 项通过、零失败、零忽略，147.02 秒**，包含既有 1 米跳跃、背包拖拽、合成、存读和动物联机回归。1,142 份既有配置／样本、原始用户存档、旧体验程序和 users.md 的哈希保持。协议仍为 41，最大存档格式仍为 13。性能缓存工作留在原有 stash，本批未混入。

本地证据：target/hud-feedback-native-v1/report.json、target/hud-feedback-full-tests.log、target/hud-feedback-clippy.log、target/hud-feedback-build.log 和 target/hud-feedback-audit.json。可通过 tools/verify_hud_feedback_native.py 对全新 target 子目录重新验收。机器报告、截图、程序、压缩产物均不提交。

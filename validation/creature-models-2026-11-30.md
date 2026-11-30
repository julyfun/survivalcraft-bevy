# 动物模型与皮肤引用

原先显示层只从四足动物表取模型名，其他动物直接用实体模板名找 GLB。因此 Bass_Sea／Bass_Freshwater 和 Ray_Brown／Ray_Yellow 会请求不存在的同名模型，实际应共享 Bass 和 Ray 几何、分别使用各自皮肤。

新增只读的 creature_visual 引用层，沿原版实体和组件继承读取 FourLeggedModel、FishModel、BirdModel、FlightlessBirdModel、HumanModel 的 ModelName 与 TextureOverride。解析结果一次缓存，既有显式旧身份保留原查找回退；wildlife 用解析后的模型与每个动物独立的皮肤材质。没有改变 Core 行为、身体、存档或联机协议，也没有用临时复制模型文件的办法绕开引用错误。

直接解包原版 2.4.40.8 可执行文件的嵌入 PK2：原程序 SHA-256 为 74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71，包内 772 项。Database、Bass／Ray 模型和两种鲈鱼／两种鳐鱼皮肤共七项，与现有导入结果逐字节一致。数据库实际解析出 68 个非空模型配置。原版包中没有 Alpaca 资源，数据库仍保留 Alpaca、Alpaca_Shorn、Alpaca_White 配置；生成蛋列表也不含羊驼。这些未随包提供的素材仍是缺口，未改成替代动物。

专项验证 50 类生成蛋生物的模型文件、实际 GLB 网格及各自皮肤存在，46 套既有四足动物模型引用保持一致。首轮专项发现抽象模板的空 ModelName 被当成有效引用，两个检查失败；现已过滤空字段并加入抽象模板断言，最终专项与全量通过。失败日志保留为 target/creature-models-focused-tests.log，没有覆盖成成功结果。

原生验收是 Runtime 前声明的暂停资源画廊，八种动物通过正常 Core 创建接口进入客户端复制列表，之后仅发送普通暂停 Input、只读检查和截图。没有运行后 Core／复制状态／相机写入。此场景专门验证模型与皮肤，不宣称鱼类在陆地上的行为或原版完整帧相同。

| 模板 | 几何 | 每窗口实际网格部件 |
| --- | --- | --- |
| Bass_Sea / Bass_Freshwater | Bass | 各 3 |
| Ray_Yellow / Ray_Brown | Ray | 各 3 |
| Seagull | Seagull | 7 |
| Shark_Tiger | Shark_Tiger | 4 |
| Cow_Brown | Cow | 6 |
| Ostrich | Ostrich | 5 |

中文创造 DPI 1、英文生存 DPI 2 两个隐藏原生进程均退出 0；每个窗口 34 个网格部件与原 GLB 的全部图元数相符，全部实际材质指向各自已加载的原版皮肤。已目检截图中的八种动物，黄鳐／褐鳐和两种鲈鱼的皮肤独立。随后又回放中文创造／中文生存／英文 DPI 2 的拾取、HUD、背包开关与保存，共三进程九图通过；本批共五组原生验收、11 张截图。

最终 **385 项全量通过、零失败、零忽略，76.52 秒**，包含既有 1 米跳跃、动物行为、背包、合成与联机存读；格式、严格全目标 Clippy 和客户端构建通过。协议仍为 41，最大存档仍为 13。1,142 份既有配置／样本、原始用户存档、users.md 和此前三个体验程序哈希保持，用户旧窗口未被关闭。截图、机器报告与导入素材均不提交。

本地证据：target/creature-models-source-audit.json、target/creature-models-native-v1/report.json、target/creature-models-hud-native-v1/report.json、target/creature-models-full-tests.log、target/creature-models-clippy.log、target/creature-models-final-audit.json。可用 tools/verify_creature_models_native.py 对全新 target 子目录重跑原生资源验收。

鱼类完整摆尾／张嘴／咬击动画与伤害时机、飞鸟完整骨骼动画、其他专用模型仍需继续补齐。此次修复让模型引用与皮肤符合原版资源定义，不据此宣称这些机制已完成。

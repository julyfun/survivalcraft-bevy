# 字体、自我查看、合成预览及工作台反馈

普通 Text 和可编辑的世界名称／种子字段共用原版 Pericles 字体适配。原版提供位图字体而非 TTF，因此导入工具将 12／18／24／32 四套原始字形包装为 Bevy 支持的 sbix 字体，没有重新描字。376 个字形的透明度像素与字宽对照通过，两次生成字节一致；缓存仅保留在忽略的 assets/imported。原有 BitmapText 保持原版绘制路径，混合文本按字形回退语言配置的 Unicode 字体。适配监听内容及字号变化，避免重复触发字体布局。

左上角新增原版 ClothingButton 图标，按住 Alt 点击进入现有身体／装备界面，C 键保留。它和背包按钮可以相互切换，再次点击关闭；切换时清理旧拖动和拆分手势。按钮只改变本地页面，并经现有 CloseCrafting 指令释放服务端合成上下文，不改写物品复制状态。

新出现的合成结果原先在专用图标完成前显示 Blocks 图集平面瓦片，随后换成正确图标。已改为准备完成前留空，并根据拥有的材料预加载可能产物的显示资源；客户端不计算配方结果。回归检查缓存缺失、图标准备完成、切换另一结果时不显示旧图；原生回放则用普通拖放把拾取的木头放入随身合成格，由服务端生成 12 块木板，逐帧检查结果格只显示对应缓存图标，之后将材料拖回。

工作台原版 GetFaceTextureSlot 的六面都返回木板槽 4，但实际地形使用独立网格，不能按普通方块贴图。直接执行原版 2.4.40.8 初始化方法取得 104 顶点、156 索引、UV 和顶点颜色，两次独立导出与新增必要运行配置逐字节一致，SHA-256 为 b600ca306e44c2c67002d64e3f2a687fc86af7aac36100f042dbf001ff72d483。原版整格碰撞箱保留，六面透明标志及四种顶点颜色进入地形网格。原程序 SHA-256 为 74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71。

验收使用独立 target 存档和程序，运行后仅普通键盘／拾取／拖放事件与只读观察，没有 Core、物品复制状态或相机注入。身体目标实际 GPU 像素及透明背景独立检查。截图、日志、机器报告、字体和程序不提交，不宣称原版整屏逐像素一致。

首轮新工作台测试漏生成相邻区块，已修正测试场景；首轮 HUD 检查误把初始截图前尚未记录的字体计数当作失败，已补齐初始帧观察。目检发现 EditableText 未经过普通 Text 的字体适配，已将其纳入通用路径并增加每帧输入框字体检查。失败证据保留在 target/ui-feedback-full-tests.log、target/ui-feedback-native-v1.log。

最终程序的中文创造 DPI 1、中文生存 DPI 1、英文生存 DPI 2 三组 HUD 回放共 17 张截图通过。身体目标各有 62,914 个非透明像素，背景保持透明；两组生存配方均逐帧检查结果图标，回退材料后正常关闭。普通 Text 的原版字体逐帧检查通过，已目检英文自我查看及合成界面、桌面／桌腿纹理。中英文主流程各 29 张、中文属性 20 张共 78 张原生截图通过，并在每个可编辑字段存活期间逐帧断言原版字体，已目检英文名称／种子实际字形。本批最终共六个原生进程、95 张截图通过，不将旧程序的重跑数量叠加到最终结果。

最终全量显式启用原版素材用例：**388 项通过、零失败、零忽略，77.35 秒**。格式、严格全目标 Clippy、客户端构建与中英文字体资源检查通过。1,142 份既有配置／样本、users.md、原始用户存档哈希保持；历史清理前登记的 19 个预览程序哈希保持，新程序使用独立名称，用户旧窗口未关闭。只新增约 10 KB 的必要工作台运行几何，不提交字体、截图、机器报告或压缩产物。协议仍为 41，最大存档仍为 13。

最终体验程序为 target/dev/debug/survivalcraft-bevy-ui-feedback-preview-v2.exe，SHA-256 为 e3034efd2132f84a6373dcbb7957aad23475e0127e9a4d1c451436b56e08620d。tools/play.ps1 自动补齐旧素材目录中缺失的字体缓存；退出旧体验窗口后运行同一命令即可使用新版，英文可加 -Locale en-US。

本地证据：target/ui-feedback-native-final-v1/report.json、target/ui-feedback-frontend-native-final-v2/report.json、target/ui-feedback-full-tests-final.log、target/ui-feedback-clippy-final-v2.log、target/ui-feedback-font-source-check-final.json、target/ui-feedback-preservation-audit.json。可以使用 tools/verify_hud_feedback_native.py 和 tools/verify_ui_feedback_frontend.py 对新的 target 子目录重跑。

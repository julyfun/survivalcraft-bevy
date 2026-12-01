# 六项体验反馈：实现与验收范围（2026-12-01）

本批优先处理挖掘声音、右上角性能显示、移动镜头的纹理闪烁、南瓜绘制、后续 mod 边界和新世界调试物资。保留既有主要机制；客户端不新增任意写入服务器库存的调试协议。

## 实现

- 原版 `SettingsManager.Initialize` 默认 `SoundsVolume=0.5`。客户端统一以该音量参与正常混音并在最后执行原版限制，避免原先 1.0 的默认值。木头／泥土四份 WAV 的 PCM 包装摘要与原始内容目录一致。新增私有挖掘场景，观察所有实际 AudioSink，覆盖橡木、桦木、云杉、金合欢、白杨、木板和泥土；这不是扬声器录音或主观听感验收。
- 右上角显示 FPS、CPU 应用帧耗时和 GPU 渲染耗时。GPU 使用 Bevy 实测时间戳，剔除重复的嵌套区间和过期记录；没有测量时显示 `—`。设置页可点击开关并保存。
- 世界 Blocks 图集生成五级 mipmap，使用 PointMipLinear、Clamp、最大 LOD 4；放大仍为像素采样。UI 图标不改采样。原版有这一过滤选项但默认关闭，本项目为减轻用户反馈的闪烁而启用。不能把 mipmap 等同于完整时域抗锯齿。
- 实际执行原版地面南瓜 32 状态，成熟主体几何已对齐；幼苗／藤叶层的贴图边距与奇偶格镜像存在差异，已修正并增加实际地形网格对照。用户进一步确认问题在地面，仍继续核对具体外观，不能以手持修复替代地面反馈。另一个绘制缺口是自然成熟与奇数尺寸状态没有进入仅含创造物品条目的绘制表，手持／掉落走备用网格。补齐状态查找与八个缺失条目，复用相同已有几何；新增运行数据 74,608 字节，不压缩。原始完整导出留在本地，绘制表 CI 仅保留四个直接原版检查点；地形另有四个检查点（13,490 字节）。
- 调试物资默认关闭。在设置中打开后仅作用于随后新建的世界；附近放置五个分类箱，包含主要工具、武器、弓箭、食物、方块和电路材料。遵守正常堆叠上限，真实箱子／库存按正常存档保存。读取现有世界不再发放。
- 物资清单外置于 `assets/config/debug-starter-chests.json`，使用稳定类型名、版本和经过检查的数据。客户端设置、内容解析、服务器初始化和正常网络交互保持分离。未来完整 mod 系统仍需命名空间、注册、依赖、存档迁移、联网校验等工作，详见 [mod 边界](../docs/modding-boundaries.zh-CN.md)。

## 验收命令

以下路径必须使用新的私有 target 子目录，不能指向用户存档。运行包与结果摘要在完成原生验收后记录。

```powershell
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo build-dev
python tools/verify_feedback_mining_audio_native.py --binary target/dev/debug/survivalcraft-bevy-motion-icons-rain-v3.exe --save-dir target/feedback-six-audio-v3
python tools/verify_hud_feedback_native.py --binary target/dev/debug/survivalcraft-bevy-motion-icons-rain-v3.exe --save-dir target/feedback-six-ui-v3
cargo test-dev -- --test-threads 4
cargo test-dev -- --ignored --test-threads 4
```

物资箱耦合验收使用本地和 TCP 两种客户端、两种所有者顺序，正常打开容器、取出弓箭、给弓装箭、保存并实际重启；不在 Runtime 接管后直接修改库存。源几何比对不代表原版 GPU 整帧像素比对；UI 测试使用应用内合成输入，不宣称物理鼠标操作。

## 本轮额外校正

最初地形导出只给地形单元写入了 15 级光，但传给 GenerateTerrainVertices 的 value 未带光位；交叉面直接读取 value 的光，因此植物层颜色实际为零级光。v2 对导出参数补齐光位，与声明的 15 级条件一致，旧原始结果留存。运行时主体几何表未重写。

GPU 汇总从两两比较改为按路径分量排序后扫描，避免图标预热时的大量区间导致平方增长的计算；缺失测量仍不造数。隐藏音效测试补齐已有无焦点验收标记，不改变正常游戏的失焦暂停规则。

完整单元与耦合回归已执行 407 项：默认 374 项零失败（294.44 秒），原版素材测试显式补跑 33 项零失败（24.74 秒）。本轮地面网格专项四检查点通过；完整独立绘制表 32 状态／192 上下文／12,672 顶点最大差异 0。后一项尚非原版 GPU 整帧比对。

后续移动／图标／菜单雨批次已完成两组原生验收，覆盖同一设置页的性能及物资开关链路；用户也已手动验收物资箱。上面的独立发声音效命令仍作为待执行专项保留，不将 PCM 摘要一致扩大为扬声器听感已验收。

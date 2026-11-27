# 雨声与雨雪落点效果验收（2026-11-27）

客户端接入原版雨声扫描、落点水花和雪屑。服务器继续负责天气和环境作用，协议保持 16，未更改存档结构。课程使用 target 下的隔离存档。

## 原版逐字段证据

两个导出工具调用实际、未改写的 2.4.40.8 方法，按 manifest 校验程序集。雨声 10 组 / 2,400 帧，落点 14 组 / 1,260 帧 / 24,273 个保留粒子状态、2,048 个方块探针及 11,776 个顶点全部匹配；见 weather-effects-verify-report.json。两组原始 JSON、gzip 和 manifest 的独立重复导出逐字节相同，见 rainsound24-integrity.json 与 weathersplash24-integrity.json。

雨声保留 15×15 柱扫描、31.20089340209961 归一化、原版实时扫描相位、高度衰减、音量平滑及设置相关的播放阈值。原版 Sound 使用初始化锁和空 native voice 接受真实音量/播放调用，未录制原版设备输出。客户端使用导入的 Audio/Rain.wav 和实际 Bevy AudioSink。

落点保留原版 150/100 槽、随机向量、复用状态、速度衰减、生命周期、UV 翻转、字节颜色和朝向规则。原版不支持表面上的非活动雨槽可能保留 NaN 尺寸；CPU 状态保留，JSON 用 null 表示，Bevy 提交时仅跳过非有限四边形并记录计数。生产更新先模拟已有落点再接收降水柱的新落点，与原版插入/更新顺序一致。

## 原生表现与普通操作

weather-effects-native-0.png/json 与对应 -roof 文件记录雨天；weather-effects-native-2.png/json 与对应 -roof 文件记录雪天。普通移动输入让角色从 x=0.5 走到 x=13.53049 的石屋顶下，z 保持 6.5；未直接传送修改位置。四张图显示生产世界和 HUD，落点回调、活动粒子及实际网格有对应记录。

雨天露天真实 AudioSink 音量约 1，进入屋顶后约 0.25969；雪天雨声为 0 且暂停。源包络和实际 sink 一致。tools/check_weather_effects_native.py 的检查全部通过，见 weather-effects-native-checks.json。这是实际播放状态验收，不声称已经录制物理扬声器或回环音频。

原版 AlphaBlend 使用 ONE / ONE_MINUS_SRC_ALPHA。降水柱改为预乘混合、只读深度；落点使用预乘混合、写深度、丢弃零 alpha。tools/check_weather_blending_native.py 检查实际生产材质工厂、同网格近处先于远处的图元和原版落点纹理：5 组探针、30,420 个像素最大 RGB 差均为 0，7 项检查全部通过。见 weather-blending-native.png/json 和 weather-blending-native-checks.json。这是 Bevy GPU 与源混合/深度规则的对照，不是原版整屏像素等同。

## 构建与范围

85 项全量测试（含忽略项）、cargo fmt --check 和严格 Clippy 通过。已有 32 组权威回归及双 TCP 雨雪环境证据仍见 weather-2026-11-27.md；本阶段新增的是客户端表现。

```powershell
cargo test-dev -- --include-ignored
cargo dev -- --verify-weather-effects
cargo clippy --locked --features dev --target-dir target/dev -- -D warnings
cargo dev -- --capture-weather-effects --save-dir target/weather-effects-rain-qa
cargo dev -- --capture-weather-effects --time-of-year 0.625 --save-dir target/weather-effects-snow-qa
cargo dev -- --capture-weather-blending --save-dir target/weather-blending-qa
python tools/check_weather_effects_native.py
python tools/check_weather_blending_native.py
```

雷电/雷声、完整天空和地表高度雾、冻融/积雪、落叶物候及整体游戏复现仍待推进。上述验收不覆盖这些系统，也不把雨声加入客户端视为完整天气随机流已经对齐。

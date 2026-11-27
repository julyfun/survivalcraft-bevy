# 挖掘材质音与权威声音事件（2026-11-28）

本阶段协议 **21**。Core 根据已验证的途中敲击/完成破坏选择原版材质、具体变体、随机音高和事件编号，按各客户端权威位置计算音量与排队时间。客户端只处理只读声音事件、到期/拥挤规则和播放；Input、Intent、ClientMessage 未新增音效或状态设置入口，单人和 TCP 继续共用同一个 Core/Runtime。

## 原版证据

- 实际执行 SoundMaterials.Load/PlayImpactSound 及原版 Audio 的随机选择、音量/延迟计算：**36,120 次**调用，**23,240 条**排队记录及前后 RNG 状态一致。含空材质、零音量、不同高度/距离和无监听者。
- 所有 258 个注册方块、每个 262,144 种 packed data，合计 **67,633,152 次**实际 GetSoundMaterialName 调用后无损压缩。家具仅空设计库。映射取自原版 Database.xml，实际 ContentManager.Initialize 从程序集内嵌包加载，List 的真实顺序用于变体选择。
- **4,097 次**实际 AudioManager.ToEnginePitch 的 f32 输出一致。另有 73 次实际原版音高/变体连续调用，使用明确指定的测试世界种子，供真实进程重启后的序列接续对照。
- 原版 SubsystemAudio.Update/PlaySound **7 条轨迹 / 126 帧**，及私有 UpdateCongestion **210 次**调用一致。保留具体文件名的拥挤状态、严格可听门限、静音/快进/fixed-step 的到期丢弃，以及原版不寻常的 `realTime - LastPlayedTime >= 0` 条件。

原版拥挤方法读取真实 Stopwatch。采样控制时钟偏移并记录方法内部实际读到的 LastUpdateTime，作为回放输入，不修改方法或伪造固定时钟；这两份带时间记录的文件不声称可逐字节重采。五份确定性生成文件和属性表独立重采逐字节相同。排队测试用缺失探针资源走原版已有异常捕获路径，不声称原版设备实际播放。[夹具范围](../tests/fixtures/materialaudio24/README.md)、[数值报告](material-audio-source-report.json)。

## 权威与运行验收

106 项全量测试（含 ignored）、严格 Clippy 和 37 组完整权威回归通过。新增六种本地/TCP 对换、近/中/远观察者组合：双方共享服务器选定的变体/音高/编号，按各自权威视点使用原版三维距离衰减和延迟，保存 RNG 与编号并拒绝伪造声音输入。acting player 暂离 Core.players 时仍使用其权威位置。[报告](material-audio-authority-report.json)、[完整套件](material-audio-authority-suite.json)。

两个独立生产 ServerApp 进程、两个 Python TCP 客户端只用正常瞄准/挖掘/停止和获确认的 Save。第一会话玻璃产生十二次敲击和一次破坏，具体变体/音高逐项与原版流一致；真实重启后不重播旧事件，继续挖染色木块，序列和实际保存的两个 RNG 状态继续与原版调用一致。[实际进程报告](material-audio-server-probe.json)。

`--capture-material-audio` 只在 Runtime 接管前准备独立课程，其后发正常 Input/Save，并等待 Saved 确认后退出。实际观察到 **13 个 Bevy AudioSink**，逐项读取音量/速度；途中音量 0.5、破坏音量 1，使用整数格 `[0,66,1]` 而非碎屑 HitPoint。距离延迟约 0.02981555 秒，三种导入玻璃音均被选中，音效全部结束、实体退场、队列清空。[原生报告](material-audio-world-report.json)、[检查](material-audio-world-checks.json)。

资源目录的 SHA-256 针对原始 SoundBuffer 载荷，不是 WAV 封装。验收按原版读取布局，将 WAV 的声道、采样率和 PCM 数据还原为原始载荷并比较哈希，三种实际播放资源全部匹配。不声称录制或比较了扬声器输出波形。

正式根可执行文件独立复核数值报告，与开发预览完全相同，并重新通过 13 个 AudioSink 的原生采集。原普通大陆先备份，再以私有副本运行实际服务器 930 tick，连续自动保存保留累计时间 17733.47315081548、154 条编辑和全部既有玩法字段。正式程序已重开并保持暂停；更新前后对照相同，新增音效状态为 null，未推进音效 RNG。821 份历史数值夹具/属性数据未修改。见[旧存档报告](material-audio-ordinary-save-report.json)、[架构报告](material-audio-architecture-report.json)及[阶段报告](material-audio-stage-report.json)。

## 架构适配与剩余范围

服务器为音效使用独立的 pitch/clip RNG 和持久化编号，保存后接续，不消耗方块掉落等玩法 RNG。与原版整个世界混用的全局音频随机流不同，这是可重连权威联机的明确适配。每客户端按自身权威位置解决单视点声音，保持原版 pan=0；客户端使用共享 GameTime 排队，以 Bevy 真实帧时钟处理拥挤，普通固定 30 Hz 不当作原版睡眠/加速 FixedTimeStep 静音模式。

客户端设备观察记录有界，结束的 AudioSink 和实体按播放设置释放；没有为每次声音永久保留诊断记录。旧的固定石头破坏音已由此路径替换。

本轮接入的是挖掘途中与完成破坏的材质音。脚步节拍/湿脚/动物自定义脚步、投射物/家具等其他调用点、完整控制器冷却、力量/耐力/疾病、提示 UI、完整第一人称动画、完整共享音频系统和公网安全/弱网仍需继续移植。不能把这些原版子方法与设备验收计为完整声音或完整原版游戏完成。

```powershell
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo dev -- --verify-material-audio
cargo dev -- --verify-multiplayer
cargo dev -- --capture-material-audio --save-dir target/material-audio-native-fresh
python tools/check_material_audio_world.py --save target/material-audio-native-fresh/survival-material-audio-course-42.server.json
# 直接启动程序先把 target/dev/debug/deps 加到 PATH。
python tools/verify_material_audio_server.py --binary target/dev/debug/survivalcraft-bevy.exe --save-dir target/material-audio-tcp-fresh
```

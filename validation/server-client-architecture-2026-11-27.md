# 服务端权威架构与调试边界核对

正式运行仍使用服务器权威 server-client 架构，目标覆盖单人本地服务端、局域网与未来公网连接。当前协议为 17。调试不能成为绕开该架构的正式玩法路径。

此首段为天空阶段检查点；最新梯子/运动回调阶段协议保持 **21**，见文末补充。各阶段证据保留当时版本。

## 代码中的实际边界

| 入口/状态 | 当前实现 |
| --- | --- |
| 单人 | main 创建 Core 后移交 Client.local → LocalHost.start。Core 被移动进独立线程的 Runtime，使用无窗口 Bevy MinimalPlugins ServerApp；客户端持有传输队列和线程退出句柄 |
| 独立服务器 | `--server ADDRESS` 运行相同 Runtime/Core 并提前返回，不构造图形 DefaultPlugins、窗口或音频 |
| 远程客户端 | `--connect ADDRESS` 走 Client.remote，连接服务器并接收 Welcome；不调用创建本地 Core 的分支 |
| 操作 | 客户端发送带序号/tick 的 Input/Intent，Runtime 绑定连接身份，Core 验证距离、权限、修订、碰撞和消耗并执行固定 30 Hz 模拟 |
| 复制 | Welcome/Snapshot/Chunk 提供只读状态。客户端 Terrain 是复制缓存，相机位置取权威快照，UI 数值由快照更新 |
| 存档 | Core/Runtime 写世界存档；客户端 checkpoint 只排队 Save 意图。远程客户端本地仅写重连凭证 |
| 本轮云时钟 | Core.calendar.game_time → Welcome/Snapshot.game_time → Session.game_time → 天空/云层表现。客户端无设置该时钟的意图字段 |

核对入口为 src/main.rs、src/server.rs、src/authority.rs、src/client.rs、src/protocol.rs 和 src/sky.rs。客户端自己更新的网格、插值、粒子、音频、相机朝向和 UI 属于表现；不能因此增加权威玩法或世界存档写入。

## 调试入口如何隔离

`--capture-sky` 明确开启只渲染原版几何的固定场景，对照 Bevy 材质/投影/混合。这些输入进入 sky::Override，不进入 Core、协议意图或正式存档。默认 Override 为 None，唯一写入入口由显式验收开关控制。该采集同时标注 source_geometry_injection=true，不当作生产玩法或联网完成证据。

`--capture-sky-world` 不开启该 override，使用生产本地 ServerApp 和快照。测试只提交静止移动与正常视角输入，未传送位置。课程的固定初始世界在服务器启动前创建；其后正常操作继续走原有服务器规则。课程与采集采用 target 下的隔离目录，不替换普通世界。

movement/capture 课程与 `--connect` 同用会被 main 拒绝。用于渲染验收的固定输入、用于原版纯函数回放的样本，以及真实服务器进程的联机验收分别保留证据。

## 实际运行证据

- 88 项全量测试及严格 Clippy 通过，33 组完整权威回归见 sky-multiplayer-report.json。新增 sky_clock 组覆盖本地拥有者、晚加入的真实 TCP 观察者、暂停、非法时钟输入及读档。
- tools/verify_sky_server.py 连接单独启动的生产 `--server --flat --seed 42` 进程，未使用 capture/course 开关。两个独立 Python TCP 客户端通过普通意图推进/暂停，晚加入 Welcome 和两端快照都使用共享时钟。完整合法 Input 附加 game_time 字段后被拒绝。见 sky-server-session-probe.json。
- 原服务端退出保存后，再启动同一目录的真实服务端，两端观察到累计世界时间保留、会话时钟归零。没有用课程重置冒充读档。见 sky-server-reload-probe.json。
- 独立服务端进程的窗口句柄为零，见 sky-headless-process.json。四个生产天空截图未注入原版几何，48 项检查见 sky-world-checks.json。

这些证明当前链路的权威边界及本轮时钟接入；没有声称完整原版玩法或公网产品能力已经完成。公网鉴权/加密、服务器发现与网络适配、断线自动恢复、弱网整形和跨平台实测仍须继续完善。后续新增机制必须继续落在同一 Core 权威边界中。

## 2026-11-28 世界雾补充核对

本轮只修改客户端材质与显式采集工具，Core/Runtime、协议与连接实现保持不变，仍为协议 17；见 world-fog-architecture-report.json。完整 33 组权威回归重新通过。tools/verify_world_fog_peer.py 启动生产本地主机并连接真实 TCP 玩家，仅发送普通 Input；156 份正常快照中的移动驱动实际世界人物，原生截图同时显示动物与 TCP 人物。没有服务器位置设置、客户端快照改写或渲染 uniform 注入。固定材质探针单独标注注入，且与 --connect 混用会被正式入口拒绝。详见 world-fog-peer-report.json 与 world-fog-2026-11-28.md。

## 2026-11-28 星空补充核对

星点固定几何采用原版独立种子 10，仅在客户端渲染初始化时生成，不消耗服务端玩法 RNG。时刻、年份和降水仍来自 Session 的权威快照，世界位置来自正常玩家快照；不是用本地启动时钟推进天象。Core、Runtime、协议、连接、日历、天气和 RNG 文件与上一提交一致，详见 stars-architecture-report.json。完整 33 组权威回归重新通过。

固定星点 GPU 探针标注 uniform 注入，远程连接与该课程混用被入口拒绝；正常世界采集还断言 sky::Override=None。夏夜、冬夜、白天和雨夜共 42 项生产检查通过。夜间下潜使用明确的课程日历初值，在服务器接管前创建，之后保持普通移动输入和正常季节推进；没有新增设置时间、位置或天气的正式客户端意图。详见 stars-world-checks.json、stars-liquid-route-checks.json。公网完整能力仍按既有边界继续完善。

## 2026-11-28 雷击与普通碎屑补充核对

自然雷击由 Core 使用权威天气、区块和身体生成，保存 RNG、编号与统计；客户端接收只读状态和声音/视觉事件。闪电衰减按服务器 tick 执行，客户端视觉抖动使用独立随机流。普通方块碎屑继续从相同 Core 的挖掘、传播、投射物和雷击规则发出，服务器解析方块工厂和气候颜色，保存 next_debris；客户端只在只读地形副本上模拟粒子与绘制。

协议 19 仅扩展服务端效果数据和每批最多 512 条的 DebrisBatch；Input、Intent、ClientMessage 与前一提交逐字相同，未增加设置位置、生命、天气或碎屑入口。批量发送保留原有 Wire 帧/队列及接收消息数量保护。本地队列与 TCP 使用相同发送逻辑，1,025 条合成传输事件完整到达；合成传输测试不当作生产玩法证据。

10 种普通挖掘本地/TCP 对换组合、四种自然雷击组合，以及两个真实独立生产服务端进程/双 Python TCP 客户端验证通过。课程仅在新存档且 Runtime 接管前设置世界；其后仅发送正常 Input/Save。原生粒子画面采集没有后续位置或材质参数注入，透明退化网格预热仅是生产渲染管线准备，不产生像素或消耗 RNG。正式存档先以私有副本通过真实服务器连续自动保存。详见 [碎屑验收与范围](block-debris-2026-11-28.md)。公网鉴权、加密、弱网与自动恢复仍未完成。

## 2026-11-28 挖掘节拍补充核对

协议 20 的 poking / dig_time 仅在服务器 PlayerView 中增加，Input、Intent、ClientMessage 与 e077408 一致；Runtime、LocalHost 和 Wire 未新增调试旁路。Core 拥有开始时间、挥动相位、工具等级检查及 17/50 片事件，单人本地和远程 TCP 共用相同规则。客户端使用只读相位做手臂/手持物增量动画，用只读 DigTime 决定 0.2 秒裂纹门限，不推进独立挖掘时钟，不决定方块何时破坏。

新正常权威验收在 Runtime 前准备课程和身份，其后所有操作及保存均走正常 Input/Save；本地/TCP 对换各比较原版 95 帧相位、进度与 DigTime。真实双 TCP 客户端连接两个独立生产服务端进程，验证事件时间、跨端一致、保存编号、重启后瞬态清零和不重播旧效果。原生验收另读取绘制后的组件状态并保存实际截图，没有几何、材质参数或后续位置注入。显式 --capture-lightning 也纳入独立课程与互斥检查，不能混入正常挖掘课程或远程连接。

这些证明本阶段正规权威路径，不等于完整原版控制器、完整第一人称或公网条件完成。力量/耐力、玩家级动作冷却、提示/音效与其他剩余范围详见 [挖掘验收](miner-2026-11-28.md)。

## 2026-11-28 材质敲击音补充核对

协议 21 只增加只读 MaterialSound；Input、Intent、ClientMessage 与 1124878 相同，Runtime/LocalHost/Wire 未改变。服务器拥有材质、具体文件、音高、事件编号，以及各玩家位置对应的音量/延迟；新存档初值只在 Runtime 接管前创建，其后使用正常 Input 和收到确认的 Save。单人本地 ServerApp 与 TCP 使用同一 Core。独立音效 RNG 与编号随存档续跑，不消耗掉落等玩法 RNG；这是权威联机相对原版全局音频随机流的明确适配。

六组本地/TCP 拥有者对换与近中远观察者、两个独立服务器进程和两个 Python TCP 客户端验证跨端一致、真实重启接续、不重播旧音效及拒绝伪造声音字段。正式程序原生采集实际观察 13 个 AudioSink 的音量/速度和完整退场，没有声音/几何/后续位置注入，退出前等待 Saved。821 份历史数值数据保持不变；普通存档经备份、私有副本连续自动保存和新版普通窗口复验。详见 [材质音证据](material-audio-2026-11-28.md)、[架构报告](material-audio-architecture-report.json)和[阶段报告](material-audio-stage-report.json)。公网鉴权/加密、弱网与自动恢复继续按既有边界推进。

## 2026-11-28 玩家脚步补充核对

协议保持 21，协议全文、Runtime/LocalHost/Wire 与 1387b61 一致；客户端仍只发正常 Input/Intent。服务器在全部 Body 更新后推进瞬态步态相位，从权威身体位置/速度、地形/站立值、水深和湿度选择声音，沿用持久化音效 RNG/编号和只读 MaterialSound。旧的客户端固定泥土/石头音分支移除，不增加设置相位或声音的客户端入口。

新课程和身份在 Runtime 接管前创建，生产 CLI 只对新存档设置课程，重启保留实际进度；远程连接/混合课程三种真实调用均被拒绝且不创建保存目录。两种本地/TCP 对换只使用正常 Input 和收到确认的 Save，核对 528 帧/26 条声音；两个独立服务器进程和两个 Python TCP 客户端正常步行、暂停、真实重启后接续 RNG 与编号，无旧声音重播。原生窗口未注入声音/几何/后续位置，实际播放 25 个 AudioSink，11 个原始资源 PCM/格式哈希一致。详见[脚步证据](footsteps-2026-11-28.md)、[架构报告](footsteps-architecture-report.json)。生产梯子/SlipSpeed、动物步态、噪声感知与完整公网能力仍待实现。

## 2026-11-28 梯子与运动回调补充核对

协议全文、Input/Intent/ClientMessage 和 Runtime/LocalHost/Wire 与 5f9a81d 一致。挂梯、冷却、梯速、SlipSpeed、重力/阻力、身体碰撞变化、起跳/落地脚步及支撑变化均由同一 Core 决定。新身体运动标志与挂梯值是瞬态，按原版不保存；旧档新增梯速配置缺省 0，实际活跃时从原版实体配置刷新。客户端没有这些状态的设置接口。设备端音量/音高截断仅为原版播放规则，保留服务端排队音量作拥挤/门限判断。

数值课程只在 Runtime 前准备与原版基线相同的空衣物/站立初值，其后普通 Input/Save；普通原生/真实进程路线保留开局衣物。木/铁梯本地/TCP 对换各比 120 帧；另两组正常放置/挖梯/挖支撑使用客户端收到的 Chunk 修订。实际两个独立服务器进程/两个 TCP 客户端在梯子半途保存、关闭、重启后保留位置，通过普通输入重新挂梯、下行、登顶及跳落，无事件重播。原生采集未注入声音、几何、材质参数或后续姿态，确认上升后才结束普通跳跃输入，并在 Saved 后退出。三种远程/混合课程实际入口均拒绝且不建保存目录。

原版异常面索引在数据中保留异常，生产附着判断为不支持，避免服务器越界；原版身体墙钟降频采用共享模拟时钟，这是明确适配。原版全局音效 RNG、完整力量/耐力、骑乘/完整动画和完整公网仍按此前范围继续。详见[梯子验收](ladders-2026-11-28.md)、[架构报告](ladders-architecture-report.json)。

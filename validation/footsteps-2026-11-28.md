# 原版玩家脚步与湿脚音（2026-11-28）

本阶段保持协议 **21**，沿用只读 MaterialSound。服务器在全部身体积分/碰撞之后推进玩家步态相位，使用权威身体速度、脚下平台速度、地形/站立值、水深及湿度选择声音。客户端不累计自己的脚步距离，不决定材质或随机变体。旧的固定 1.8m 泥土/石头声音路径已替换；旧 step_distance 存档字段保留但不再推进，新步态相位为瞬态，不写入存档。

## 原版实际执行

- **4,584 次** GetFootstepSoundMaterialName/PlayFootstepSound 调用，**7,896 条**排队记录；材质、返回值、具体文件、音量、音高、pan、时间及两个 RNG 前后状态逐项一致。
- 包含水深严格大于 0.2、只将水认作水声、梯子优先级、木/金属梯子 packed 值、脚部位置加 0.1 的采样、负坐标、空气时退回站立材质、玩家湿度四次方附加声、普通生物不附加湿脚、有效/缺失自定义目录和零响度。
- **12 条 / 1,440 帧**实际 ComponentHumanModel.Update，包含基类 Update。首帧相位触发、速度严格大于 0.5、相对平台速度、梯子垂直速度、创造飞行、不存在材质、SlipSpeed、大 dt、恰好整数相位、停止/继续的相位均一致。
- 三份生成文件独立重采逐字节相同。REA 对四个原版方法的静态 CIL 检查完整、无截断；不把静态反汇编计为实际运行证据。见[REA 报告](footsteps-rea-evidence.json)、[夹具范围](../tests/fixtures/footsteps24/README.md)。

采集执行未改写的原版程序集，初始化普通依赖；噪声接收者列表为空，没有骑乘、划船、攻击或看向命令。速度读取原版 setter 限速后的真实值，排队音量/时间取原版 Audio。确定性文件不混入设备播放或墙钟拥挤的非确定输入，不声称完整人物动画或原版设备播放已验收。

## 权威接入

普通单人 ServerApp、主机和 TCP 继续共享同一 Core。玩家 HumanModel 原版配置为每米 0.48 周期；服务器在 Body (2) 全部结束后处理步态，保留 CreatureModels (10) 的相对顺序，包括后积分身体对先前身体速度的碰撞影响。声音位置取身体脚部坐标，监听位置取各玩家权威视点，复用已有的具体文件拥挤/到期规则和原生 AudioSink。

本地/TCP 拥有者对换的正常路线，各核对 **528 帧和 26 条声音**，包含木、沙、石、水和湿脚出水。双方使用相同编号/变体/音高，但距离音量/延迟分别由服务器计算；暂停不推进，保存两个 RNG 和编号，读档清空瞬态相位，伪造相位输入被拒绝。课程和身份只在 Runtime 接管前准备，其后只发送普通 Input 和收到确认的 Save。见[权威报告](footsteps-authority-report.json)。

新增验收后，**108 项**全量测试（含 ignored）、严格 Clippy 及 **38 组**完整权威回归通过。此前材质敲击音的原版数值报告保持相同。830 份历史数值夹具/属性文件未修改。

实际两个独立生产服务器进程、两个 Python TCP 客户端完成正常步行/停止、收到确认的 Save、关闭/真实重启和继续行走。第一会话 26 条声音，重启后继续 4 条，next_sound=31；保存 RNG 在继续前保持一致，继续后正常推进，双方编号/文件/音高/位置相同，无旧声音重播。见[真实进程报告](footsteps-server-probe.json)。

原生窗口经过木地板、沙、石、浅水和湿脚出水，26 条事件中实际观察 **25 个 AudioSink**，1 条未达原版可听门限；逐项检查原生音量/速度，队列清空、播放实体全部退场。11 个实际播放资源的 WAV PCM/格式还原为原始 SoundBuffer 后哈希相同；保存收到服务器确认。截图仅是普通课程的画面上下文，不声称原版整屏像素或扬声器波形已匹配。见[原生报告](footsteps-world-report.json)、[检查](footsteps-world-checks.json)及[截图](footsteps-world.png)。

普通大陆的私有副本在真实服务器连续运行 930 tick、自动保存间隔 450 tick，累计时间 17733.47315081548、154 条编辑及既有玩法字段保持不变；原存档未被课程改写。见[存档报告](footsteps-ordinary-save-report.json)。正式根程序的原版回放与预览报告一致；更新前另作备份，正式窗口重开并保持暂停，观察到新版实际自动保存后，既有玩法字段仍与关闭后的基线及备份相同。见[阶段报告](footsteps-stage-report.json)及[架构报告](footsteps-architecture-report.json)。

## 接入范围

本轮接入普通玩家地面步态、脚下材质、水声和湿脚附加声。虽然原版回放覆盖梯子、SlipSpeed 和自定义目录分支，生产梯子攀爬/打滑状态、动物步态及实际自定义声音配置、起跳/落地回调、噪声接收/动物感知、骑乘、完整人物模型/Bob 动画仍待接入，不能据此声称完整脚步/动物/人物体验已完成。

独立音效 RNG/编号继续采用明确的权威联机适配，与原版全局音频随机流不同；不会消耗方块掉落等玩法 RNG。Input/Intent/ClientMessage、Runtime/LocalHost/Wire 未增加调试旁路。公网鉴权、加密、弱网与连接恢复继续推进。

```powershell
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo dev -- --verify-footsteps
cargo dev -- --verify-multiplayer
cargo dev -- --capture-footsteps --save-dir target/footsteps-native-fresh
python tools/check_footsteps_world.py --save target/footsteps-native-fresh/survival-footsteps-course-42.server.json
python tools/verify_footsteps_server.py --binary target/dev/debug/survivalcraft-bevy.exe --save-dir target/footsteps-tcp-fresh
```

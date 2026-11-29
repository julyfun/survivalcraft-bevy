# 走禽随机觅食与踢击验收（2026-11-30）

本批把原版 RandomFeedBehavior 与 FlightlessBirdModel 接入正式共享 Core。元数据三份为走禽基类、鸵鸟和食火鸡；基类无模型，两个具体模型恢复行走、低头、踢击、受伤和死亡姿态。不给牛或狼添加该组件。随机啄地不消耗物品，与已有掉落物取食独立；完整鸟类/动物系统仍有其他缺口。

## 已完成验证

- 全量 **296 项通过，零失败、零忽略**，保留 1 米高格跳跃、背包/合成/容器、存档和联机回归。最终队列优化后重跑通过；严格 Clippy 与格式通过。随后只整理测试模块并增加原生验收普通 W 跟随，未修改机制。
- 随机觅食原版 **80 轨迹/57,600 帧/1,976 声音**与 **1,512 组七路选择**一致，覆盖激活切换、卡住、最高地形、外部 Feed 位置、移动中替换、离地、两个 dt 不同和通用 AutoFeed=false 分支。原版默认三模板 AutoFeed 均为 true。
- 四组实际原版 Chase 队列登记与 SubsystemTime.NextFrame 调用，在到期前/等于/之后执行，核对目标不变、清空、移动和替换；实现队列时间、Chase 随机/阶段/重要度、回调目标与 Feed 状态一致。原版回调读取执行时的目标，不能捕获尸体位置；正常流程目标往往先清空，届时无操作。
- 两类具体走禽模型原版 **12 轨迹/2,160 帧/10,800 骨骼矩阵/75 声音**一致。包含 dt 与模拟时钟 delta 不同、行走阈值、倒退/打滑、离地/浮水、喂食/踢击、受伤/死亡与重载清空。模型标量最大误差 **0**，命中/随机/声音一致；矩阵最大平移/整体误差约 **1.669e-6**、线性项 **2.624e-9**，低于既有 8e-6/1e-6 门限。
- 两套最终原始导出分别独立重复，字节相同。随机觅食 SHA256 `1c4bef0849ed3ac0a94bd27309f1b47e3d5d1c0838fe21bef179df896a9fde93`；模型 SHA256 `e7fc1d7997bfa926f79b26f58c156d19022adec80c6162d39c96c4adbd6dab07`。REA **175 方法**完整、无截断。
- **6 组正式 Runtime 场景/4 次实际重启**：生存/创造 × local/TCP 的正常啄食、行走、保存重启和重新进入行为；食火鸡在两个传输下正常接触追击并由真实踢击造成低血量玩家死亡，然后登记并执行原版目标失效回调。场景低血量等只在 Runtime 创建前声明，运行期间仅 Input/Save 和只读观察，没有直接伤害或位置/时钟/物品栏注入。
- **四个独立服务进程，每个双 TCP**，两种模式各实际重启一次，验证骨骼姿态同步、重新啄食、仅随机流保存、物品栏/世界物品不变、没有声音重播。使用正常持续心跳并等命令确认；原版随机行为可能等待较久，按自然耗时等待。
- 四组最终 **原生近距离跟随**（两种模式 × en-US/DPI1、zh-CN/DPI2），共 **12 状态/12 PNG/12 保存后新快照边界**通过。普通鼠标移动适配瞄准、W 键走近至约 8 米，检查低头、站定取食脚步与恢复动作；录制玩家真实位置，物品栏和世界掉落物不变。已目检英文生存的低头与恢复图像。没有 Core/副本/摄像机或直接客户端 Input 数据覆盖，不声称物理鼠标、像素或波形一比一。

## 历史与版本

以 `0e237a496f15aa5b90682f00014dc10b48062c6f` 的 **3,377** 份工作区原始字节为基线。18 份测试重写报告先归档至独立 `target/random-feed-regenerated-baseline` 后恢复，保留原有 CRLF。普通存档只读哈希保持 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`；十份此前命名预览及本轮远景 v1 预览保持。

初期两个有效远景原生运行的十份文件和旧适配器保留在 `target/random-feed-native-distant-v1`，最终换为普通 W 跟随以便看清细节。独立服务器初期脚本因观察者 15 秒无心跳断开、以及 50 秒不足等待原版随机觅食而未通过；日志/独立场景保留，最终改用正常心跳/确认和较长等待，不修改服务端限制或随机概率。

最终命名预览：`target/dev/debug/survivalcraft-bevy-random-feed-preview-v2.exe`，SHA256 `82a948ab14e0b77ea44e8022ebc90b7a9774c7f6bd9361a91cab90556f9b6937`。全部最终原生、CLI 和独立服务器证据使用此文件。协议仍 **38**，最大存档格式仍 **9**；课程没有奶量或电路记忆，格式 **7**。新增随机流可选字段兼容旧存档，阶段/目标/计时/延迟回调与模型相位重载后重建。

## 复核

```powershell
python target/cpu-budget/run.py cargo test-dev -- --include-ignored
python target/cpu-budget/run.py cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
python target/cpu-budget/run.py cargo fmt --all -- --check
python target/cpu-budget/run.py python tools/check_random_feed_runtime.py
```

全量测试会重写历史报告；检查历史字节前应使用新的独立归档并恢复，不覆盖既有归档。日志为 `target/random-feed-final-tests.log`、`target/random-feed-clippy.log`、`target/random-feed-native-build-v2.log`。数据见本目录 `random-feed-source-state.json`、`flightless-source-report.json`、两份 `random-feed-authority-*.json`、`random-feed-server-*.json`、`random-feed-follow-native-*-check.json` 和 `random-feed-runtime-audit.json`。私有 `--random-feed-course`/`--capture-random-feed` 只接受新目录，七组非法组合在写目录前拒绝。

继续优先补主要机制。其他鸟类和水生行为/模型、产卵/孵化及自然生物生成等仍待完成，不能据本批声明完整游戏或完整动物系统复现。

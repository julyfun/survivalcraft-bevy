# 动物取食掉落物验收（2026-11-30）

本批实现地面动物对世界掉落食物的寻找、接近、低头取食、堆叠扣量、目标移除与饱食度行为。正式玩法使用共享权威 Core；单人、local queue、TCP 与独立服务器不分支。原版 73 份食性元数据中 50 个现有 Walk/Look 地面模板接入，其余专用动物行为仍有缺口。

## 结果

- 全量 289 项通过，零失败、零忽略，包含既有 1 米高格跳跃、物品/容器/合成、存档与联机回归；严格 Clippy、格式检查通过。
- 原版 12 组缓存课程共 228 事件、1,080 组六路行为选择、48 轨迹共 34,560 帧（含 1,078 声音输出）一致。逐帧检查状态/浮点位/随机/路径/数量/移除标志/模型命令及声音目录、参数和随机流。REA 151 个方法完整，无截断。
- 两次最终原始导出字节相同，SHA256 `0e7d7d6a0b8edd0e001da60dd5680c913073cf31a878d0dab50efe05f0ec91f0`。为使双精度绝对时间与原版周期判断可重复，正常分配组件直到原生哈希 %100=0，无方法补丁。
- 六组原版实际 selector/path/pilot/locomotion/body/model 探针共 5,400 帧证明牛、马、狼可从约 5 米处走近并吃一件；探针食物位置声明为静止，并在次帧调用原版移除回调。未声称这些探针与完整世界的调度、物理和渲染逐帧等同。
- 12 组正式 Runtime 场景包含 6 次实际重启：生存/创造 × local/TCP 的两次正常丢弃与取食，吃到一半保存重启，牛拒绝面包、马吃面包，玩家普通前行抢先拾取。原版临时饱食度、目标和计时重置，隔离随机流保存，物品本身正常恢复。没有 Runtime 启动后的 Core/时钟/物品栏/坐标注入。
- 四个独立服务进程（两种模式，各实际重启一次），每个接两个真实 TCP 客户端，验证正常丢弃、动物吃掉、复制一致、保存和重启。
- 四组原生运行（两种模式 × en-US/DPI1、zh-CN/DPI2）共 12 状态/12 PNG/12 保存后新快照边界。普通鼠标移动适配和 Q 键沿生产输入路径丢弃，截图可见嘴前草与低头动作，随后草消失。没有写摄像机/权威/副本数据。已目检英文生存的取食中与吃完图像；不声称物理鼠标、像素或波形一比一。
- 协议 38、最大存档格式 9 保持，无新 RPC。本私有课程没有奶量/电路记忆，格式 7。域逻辑不依赖 UI、翻译、窗口输入或移动端组件。

## 历史保护

以 `6d80bafe471ee72dd64decf6be1a2b47f02b222b` 的 3,343 份数据、夹具和验收证据的工作区原始字节为基线，18 份测试重写报告先归档到独立 `target/eating-regenerated-baseline` 后恢复，包含原有 CRLF。普通存档只读哈希保持 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`；九份旧命名预览保持。新预览独立命名 `target/dev/debug/survivalcraft-bevy-eating-preview-v1.exe`，SHA256 `089ebd71aa9cf1d66fc6535480ce65dd5fb3732d61d3164ed3634d25eb89d372`。

## 复核

```powershell
python target/cpu-budget/run.py cargo test-dev -- --include-ignored
python target/cpu-budget/run.py cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
python target/cpu-budget/run.py cargo fmt --all -- --check
python target/cpu-budget/run.py python tools/check_animal_eating_runtime.py
```

全量测试会重新生成旧报告；检查历史字节前需独立归档并恢复，不能覆盖既有历史。原始日志在 `target/eating-final-tests.log`、`target/eating-clippy.log` 和 `target/eating-native-build.log`。逐项结果见本目录 `eating-source-state.json`、三份 `eating-authority-*.json`、`eating-server-*.json`、`eating-native-*-check.json` 和汇总 `eating-runtime-audit.json`。私有原生课程要求新 `--save-dir`，七组非法组合在写目录前拒绝。

后续继续补主要机制。随机觅食/啄食、鸟类产卵/孵化及专用动物行为、其他尚缺的合成/世界交互和基础电路仍可逐项推进；本批没有宣布完整游戏或完整动物系统完成。

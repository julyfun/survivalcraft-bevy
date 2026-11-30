# 飞鸟模型验收（2026-12-01）

本批将 BirdModel 接入共享权威 Core，覆盖原版五个模板，协议 43。存档最大格式仍为 14，网络骨骼姿态从持久存档中剔除。范围与行为边界见[模型说明](../docs/bird-models.zh-CN.md)。

## 原版与运行时

- 原版 2.4.40.8 的 BirdModel.Update 为 223 条 CIL，AnimateCreature 为 368 条；使用未经修改的 REA 读取，均未截断。进一步读取了原版 Quaternion.ToYawPitchRoll，按其单精度中间值实现旋转换算。
- 实际执行原版 Update、Animate 和绝对骨骼变换：5 份继承元数据、40 条轨迹、7,200 帧、50,400 个骨骼矩阵。两次独立导出逐字节一致，SHA256 `465d228da5094a412c403a4b57ab2f5c5cc9dd89a00274569bf3e100302a144d`。包括行走/停止/倒退、振翅/收翼、俯冲严格边界、落地/浮水/空中、啄食中断、旋转/观察角度、受伤/死亡以及不同模拟时钟 delta。
- 实际 Rust 内核与运行配置加载器逐帧对照：状态和旋转角度最大误差 **0**，矩阵最大误差 `2.384185791015625e-7`，眼睛位置最大误差 `1.1920928955078125e-7`。完整原始数据留本地，CI 保留直接取得的 80 个两帧检查点，160 帧、264,103 字节明文夹具。
- **400 项全量通过，零失败、零忽略**，严格全目标 Clippy 通过。运行时覆盖生存/创造和两种传输下的实际起飞、振翅变化、双副本、暂停与四次真实重启；普通近战使海鸥死亡，骨骼归拢、生命/掉落状态与两次真实重启通过。运行后只有普通 Input/Save 和只读观察。
- 动画相位与骨骼姿态不持久化，服务器内的真实姿态继续复制。用上一版协议 42 二进制 `bc4722c7cb3b3518028234f47bfbbef295e1b4bffed8d02e9af97a4514df763c` 实际启动独立服务器，读取并重新保存本版生成的格式 13 副本，全部持久生物字段、世界时间与格式保持。原始测试存档和旧二进制哈希不变；不声称不同协议客户端可以互连。

## 原生画面与独立服务器

- **5 个实际物种 / 10 张原生截图**通过。等待真实上升起飞、速度超过 0.2 和不同翼角，验证完整图元与原版物种贴图、左右翼及其他骨骼绑定；实际应用矩阵误差 **0**。五物种图像均已目检，翼角变化为约 1.05～1.68 弧度。
- 五模型的 **35 个骨骼**，导入绑定矩阵与原版以单精度字节核对完全相同，父子层级一致。检查独立于客户端应用姿态的数学计算，防止导入资源错误被同一套变换公式掩盖。
- 对 10 张已有原生图像另做严格前景复核：最初单纯按暗度统计会误计蓝色天空，已改为定位鸟体的较暗中性/暖色像素并使用周围天空作阴性对照。鸟体区域有 **506～2,882** 个符合像素，外围天空均为 **0**；原始图像/报告保留，最终严格结果含图像哈希，见 `target/bird-native-v1/pixel-check.json`。未来原生驱动直接使用此检查。
- **10 个独立正式服务器进程、每次 2 个 TCP 客户端、5 次实际重启**通过。五种鸟均验证翼角随普通 Input 更新、同 tick 的完整副本相同、暂停固定姿态、保存不持久化模型瞬态、重启保留持久生物字段并恢复动画。场景源存档只读复制，哈希保持。
- 9 组非法私有截图启动组合在写入前拒绝，未创建目录或改变已有场景。最终严格 Clippy、构建及鸟/鱼两个完整 CLI 对照通过；全量 400 项先于随后仅增加私有原生验收入口的修改。

截图私有场景在 Runtime 创建前声明，运行后只用普通鼠标事件、Input/Save 跟随观察，未写 Core、副本、摄像机位置或骨骼。最终二进制 `target/dev/debug/survivalcraft-bevy-bird-model-preview-v1.exe`，SHA256 `eb248da0d11f6fb1f2b8ac16f518b26dfb7f3e6843ebebda014e533f7e00c0dc`。原生图像不代表原版完整画面像素一致。

原始证据：`target/bird-model-reference-v2/reference.json`、`target/bird-model-reference-v2-repeat/reference.json`、`target/bird-model-kernel-check-v1.json`、`target/bird-model-runtime-flight.json`、`target/bird-save-compat-v1/report.json`。全量日志 `target/bird-model-full-tests-v1.log`，严格检查 `target/bird-model-clippy-v2.log`。

最初原版导出脚本误把静态 Vector3.Dot 当作实例方法，失败后改为调用原版静态方法并在新目录重新导出；无效第一次输出不用于对照。此前提到企鹅不准确，本批仅按实际数据库五模板推进。

最终证据：`target/bird-model-final-cli-v1.json`、`target/bird-fish-regression-cli-v1.json`、`target/bird-native-v1/report.json`、`target/bird-native-v1/pixel-check.json`、`target/bird-server-v1/report.json` 和 `target/bird-cli-guards-final.json`。构建/严格检查分别为 `target/bird-native-build-v1.log`、`target/bird-native-clippy-v1.log`。

保护审计通过：1,142 份既有数据/夹具、19 份旧预览、users.md 和原用户存档保持原始字节；鱼类预览 `bc4722c7…`、睡眠/UI 预览 `497df719…` 另外核对保持。未重启用户游戏或写用户的活动世界。完整原版数据、生成 JSON、截图及日志留本地，仓库只增加必要的运行骨骼元数据、明文 CI 检查点与人工验收说明。

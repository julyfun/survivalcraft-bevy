# 水生模型与真实身体冰冻验收（2026-12-01）

本批新增权威鱼类模型控制器，接入游动、转向、咬击命中、受伤、死亡和真实身体冰冻。协议 42；有非零冰冻计数器的世界使用格式 14，继续读取 2～14。机制边界见 [水生模型说明](../docs/fish-models.zh-CN.md)。

## 原版与运行时

- 对原版 2.4.40.8 的 FishModel、Body、Locomotion 等进行 REA 检查，285 方法完整、没有截断。原游戏 SHA256 为 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`。
- 直接执行原版模型更新、骨骼变换及眼睛位置计算：12 份继承元数据、4 种模型的 32 条轨迹、3,840 帧、13,440 个绝对骨骼矩阵、226 次命中帧。覆盖两种摆尾、闲游/快速游动、转向、Bend/Dig 输入、攻击/取食、严格命中门槛、冰冻、受伤/死亡和旋转的眼睛。最终二次原始导出逐字节一致，SHA256 `16730732aee5c37d2cc26514439c1a7e9c60bf1eff6436a95777eaa300098423`。
- 最终可执行文件逐帧核对的标量与眼睛误差为 0，矩阵最大误差 `4.76837158203125e-7`。完整导出保留本地，CI 只保留原版直接取得的 64 帧检查点、83,379 字节明文夹具。
- 原版 Body.Update/Save 的 8 组接触、边界、冰冻、解冻与计数器保存轨迹，二次导出相同，SHA256 `60e3934592d3e7eba4505d7abfb92bb03f4040e767e4f2af8e540c2abda87257`；必要明文夹具 4,937 字节。冰冻上下文由实际冰块碰撞计算，不向模型注入伪造状态。
- 全量 **397 项通过，零失败、零忽略**。新增正式 Runtime 场景覆盖两种传输的鲨鱼真实咬伤、创造模式不产生攻击、普通近战造成鱼死亡/翻转/掉落和冰冻后正常挖冰解除；共 8 组、6 次实际重启。暂停冻结姿态，双方副本一致，重读保留生命/掉落/冰冻计数器，动画瞬时相位重建。
- 严格全目标 Clippy 通过。骨骼绑定先于动画更新，避免新模型第一帧使用未更新的绑定姿态。

## 原生画面与独立服务器

- **11 个实际物种、22 张原生截图**通过：两种鲈鱼、两种鳐鱼、三种鲨鱼、白鲸、虎鲸、梭鱼、食人鱼。每个物种的两个实际客户端姿态不同，全部模型图元、预期骨骼和原版物种贴图已加载，实际骨骼应用矩阵误差为 **0**。每张图都通过排除准星、持物与 HUD 的鱼体前景检查；已目检鲈鱼、鳐鱼、虎鲨、虎鲸、白鲸和梭鱼。进入水中的短暂原版水花覆盖层正常保留，没有为截图关闭它。
- **8 个独立正式服务器进程、每次 2 个真实 TCP 客户端**通过：鲈鱼、鳐鱼、虎鲨和虎鲸各运行并实际重启一次。同 tick 的完整生物副本相同；普通 Input 恢复动画，暂停固定姿态；保存不写模型瞬时状态，重启后全部持久字段保持且恢复自主活动。原生场景的源存档只读复制，原文件哈希保持。
- 私有截图入口的 6 组非法启动组合均在写入前拒绝，未创建目录、未改已有世界。测试截图场景只接受全新的私有目录。
- 同一最终二进制另完成英文首页的 **29 状态 / 29 截图及 1 张加载图**回归，覆盖创建、选择、读取、暂停/继续、保存、取消删除、确认删除及剩余世界重读。初次误用了历史验证脚本，其仍预期 2 个世界/10 图；原生执行本身成功，归档后按当前前端 29 步/最终 1 个世界的规则核验通过，结果为 `target/fish-home-regression-v1/current-flow-check.json`。历史报告已逐字节恢复，没有把旧脚本失败计为通过。
- 最终可执行文件 `target/dev/debug/survivalcraft-bevy-fish-ice-preview-v2.exe`，SHA256 `bc4722c7cb3b3518028234f47bfbbef295e1b4bffed8d02e9af97a4514df763c`。全帧 CLI 对照、近距原生和独立服务器均使用此文件。全量回归先于随后仅涉及验收镜头、入口保护和骨骼绑定顺序的收尾修改；最终严格 Clippy、构建与原生检查再次通过。

首轮截图揭示：虎鲸/白鲸的远距骨骼及视锥可见标记正常，但水雾会把鱼体完全遮住，因此单靠该标记不能验收画面。已保留首轮证据，私有场景改为在原版水雾范围内近距离观察，并增加排除准星、持物与 HUD 的鱼体前景像素检查；不修改生产水雾参数。最初 Python 贴图断言遗漏 `Textures/Creatures` 目录，已按原版实际路径修正。

所有场景初始状态在 Runtime 创建前声明，运行后仅普通鼠标事件适配、Input/Save 与只读观察，不写 Core、副本、摄像机或骨骼。截图不宣称物理鼠标操作，也不宣称原版完整画面逐像素一致。Bend/Dig 公式通过原版对照，但行为层尚未下发相应指令，不能称为埋沙机制完成。

## 复核入口

```powershell
cargo test --locked --features dev --target-dir target/dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
cargo fmt --all -- --check
python tools/verify_fish_models_native.py --binary <verified-exe> --save-dir target/<fresh-native-dir>
python tools/verify_fish_models_server.py --binary <verified-exe> --native-dir target/<native-dir> --save-dir target/<fresh-server-dir>
```

原始 JSON、截图、日志和完整源对照留在本地：`target/fish-model-final-cli-v2.json`、`target/fish-native-v3/report.json`、`target/fish-server-v1/report.json`、`target/fish-cli-guards-final.json`。日志为 `target/fish-ice-full-tests-v1.log`、`target/fish-native-clippy-final.log` 和 `target/fish-native-build-v2.log`。

保护审计通过：1,142 份既有运行数据/夹具、19 份旧预览、users.md、原用户存档及此前 UI 反馈预览保持原始字节。普通存档 SHA256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`，此前最新睡眠/UI 预览 SHA256 仍为 `497df7195e2d9db73527b1375ee1e5215c1ba98d1bc198dc988a6ccf8ff7a7aa`；未修改正在运行的用户世界或重启用户游戏。users.md 不修改，旧数据不清理。

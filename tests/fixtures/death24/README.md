# 原版死亡粒子与动物 Loot

目标为未修改的 Windows Survivalcraft 2.4.40.8。夹具由真实程序集调用产生，没有用 Rust 方程生成预期结果。

- `loot.json`：实际 DatabaseManager / ValuesDictionary 解析完整继承树，得到 73 个 Loot 模板。实际 ParseLootList 按值排序，再实际执行 Load、Update、Save 和新组件 Load。共 584 例、2,336 帧、1,305 个单件掉落；两张表分别测试四个种子、无死亡、时限前 1µs、恰好时限和重复更新。新组件恢复 dropped 标志后不再掉落。
- 同时实际执行 SubsystemPickables.AddPickable，拾取物 RNG 固定 42；Rust 使用模板身体包围盒中心和既有 AddPickable 对照原始生成位置／速度，最大误差 0。模板尸体期限来自实际数据库。
- `src/data/loot24.json` 是上述原版解析器输出，非手写猜测。更新年龄、死亡时间、身体和 OnFire 为明确的探针参数；不是完整原版 NPC AI 或完整 ComponentHealth 调度。
- `kill.json`：六组真实 KillParticleSystem 构造与 Simulate，默认 Random counter 在构造前初始化为 42。900 帧、18,000 个粒子状态，并实际调用泛型 ParticleSystem.Draw，读取 1,368 个排队顶点的坐标、UV 和颜色。覆盖尺寸 0、极小／较大身体、暗／中／亮照明、负坐标和高度边界、负／零／超大 dt、翻图、翻转、寿命和晚一帧退休。
- `corpse.json`：72 组实际 FourLeggedModel.AnimateCreature 死亡分支和 ComponentModel 骨骼层级计算，比较 432 个绝对骨骼矩阵，最大误差约 1.67e-6。含 Cow / Horse、四个阶段、三个朝向、两侧及零伤害偏移和非零腿角。阶段为明确参数，不冒称完整基类 Update、活体步态、AI、原版 GPU 或材料淡出已执行。
- 原版 Draw 只排队顶点，不执行 GPU Flush；这是实际方法输出，不是原版 framebuffer。生产表现使用用户授权的 Bevy 光照增强，模拟光照传播仍待完成。
- 三份确定性 JSON 使用独立新 PowerShell 进程重采；文件 SHA-256 相同。REA 的 CIL 检查单独记录，不能冒称实际运行结果。

```powershell
pwsh -NoProfile -File tools/export_loot_reference.ps1 -OutputDirectory target/death-loot-repeat
pwsh -NoProfile -File tools/export_kill_particles_reference.ps1 -OutputDirectory target/death-kill-repeat
pwsh -NoProfile -File tools/export_corpse_pose_reference.ps1 -OutputDirectory target/death-corpse-repeat
cargo dev -- --verify-death-effects
```

# FU24/1 原版熔炉证据

目标为 Windows 商店 Survivalcraft 2.4.40.8，程序集 SHA-256 见 manifest.json。
工具实际调用原版 ComponentFurnace.Update、AddSlotItems、RemoveSlotItems、
DropAllItems、Save/Load 和初始化后的 CraftingRecipesManager，不复制 C# 冶炼公式
生成期望结果。原始 JSON 以 reference.json.gz 独立保存，Rust 逐帧回放其结果。

```powershell
pwsh -NoProfile -File tools/export_furnace_reference.ps1
pwsh -NoProfile -File tools/export_furnace_reference.ps1 -OutputDirectory target/furnace-reference-repeat
python tools/check_furnace_fixtures.py --compare-other target/furnace-reference-repeat
cargo dev -- --verify-furnace
cargo test-dev -- --include-ignored
```

- 160 个场景、50,905 次操作，包括全部 68 种正热量燃料、零燃烧时长燃料、
  爆炸燃料、原版所有适用的注册热配方、输出阻塞/满槽、撤料、换燃料、
  1/2/3 输入槽、存取档和 1,500 次随机混合操作及其展开的 tick。
- 3,624 个原版热染色/脱色探针覆盖 16 种地毯颜色、全部 38 种服装、油漆颜色、
  损耗位和桶损坏后的替代物。原版动态配方的对象每次新建；这与静态注册配方
  保持对象身份的行为不同，槽位变动后的进度重置同样按原版逐帧比较。
- 2,620 个值（1024 个内容编号及 1596 个规范目录值）分别查询 7 个槽位的
  原版容量，涵盖输出/残留可作为普通存储、燃料限制及越界槽位。
- 比较可见槽位、含空槽旧值的原始槽位、float32 燃烧时间、热量、进度、
  当前配方、重新匹配标志、64/65 方块内容与数据位，以及爆炸请求的参数。
  目前所有字段零差异；独立重复导出的 JSON、gzip、manifest 逐字节相同。

原始 JSON SHA-256：
`9d43f7df9c5722aaaf8a893c733211e0efd40ef9814fc36467330b01d3d74dba`。

隔离条件：项目含空玩家集合，因此炉体使用原版默认等级 1；原版合成对照另有
热量/等级门槛探针。真实 Terrain.ChangeCell 及 TryExplodeBlock 执行不变，但方块
行为列表为空，身体集合为空，不执行后续爆炸传播或 GUI/火焰粒子。DropAllItems
在这里比较槽位与重新匹配标志，不比较随机掉落速度；该通用速度算法另有合成
容器证据。Save/Load 后原版随机发生器的初始化不是此样本的比较范围。

运行时数据 src/data/furnace24.json 取自实际初始化的方块燃料属性与服装数据。
所有正热量燃料的爆炸属性均继承 Block 的常量实现，导出器对此强制检查，
避免错误地把数据相关爆炸属性压成一个常量。后续已接入可玩的权威炉体和界面，见
[验收记录](../../../validation/furnace-2026-11-26.md)。爆炸传播仍未完成。

## FP24/1 表现补充

export_furnace_presentation_reference.ps1 调用原版 FurnaceBlock.Initialize 及
GetPlacementValue，保存 4 个方向的真实顶点/UV/面/索引/碰撞盒和 420 个放置结果。
presentation.json 独立保留，运行时使用 src/data/furnace-shapes24.json。
fire.json.gz 为未改写 ScreenSpaceFireRenderer 的 240 帧、24,000 个粒子状态，
包括 RNG、生成余量、位置/速度、寿命/动画、贴图帧与翻转；Rust 逐字段精确比较。
egg-aliases.json 来自原版 GetEggType，验证 212 个值与其目录值返回同一个
EggType/BlockMesh，供实际生下/腐坏蛋的绘制缓存复用。它不改写蛋的玩法。

presentation-manifest.json 保存三个保留文件的 SHA-256，重复导出逐字节一致。

```powershell
pwsh -NoProfile -File tools/export_furnace_presentation_reference.ps1
pwsh -NoProfile -File tools/export_furnace_presentation_reference.ps1 -OutputDirectory target/furnace-presentation-repeat
python tools/check_furnace_fixtures.py --compare-other target/furnace-reference-repeat --compare-presentation target/furnace-presentation-repeat
```

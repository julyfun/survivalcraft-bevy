# 原版四足模型与身体表现探针

目标为未改写的 Survivalcraft 2.4.40.8。`tools/export_quadruped_reference.ps1` 使用已有原版程序集和 CPU 模型缓冲初始化，实际调用 FourLeggedModel.Update、CreatureModel.Update、Animate/AnimateCreature、CalculateAbsoluteBonesTransforms，以及原版声音队列。REA CIL 证据单独保留，不冒称原版 GPU 已执行。

- 从实际 DatabaseManager / ValuesDictionary 解析 46 套完全继承参数，包含角度、步频、身体起伏、步态能力和自定义脚步目录；目录顺序来自实际 ContentManager.List。
- Cow、Horse、Giraffe 共 15 条轨迹 / 2,700 帧 / 17,100 个绝对骨骼矩阵。覆盖步行、小跑、疾驰、严格速度边界、负速度、SlipSpeed、悬空/入水、头颈分配、进食/顶撞因素及命中相位、受伤、死亡和生成/消失透明度。身体、订单、健康、LookAngles 和 Spawn 时间是明确参数，不是完整 AI 或伤害控制器。
- 同时取得实际 55 次排队声音及模型/材质/音频三条随机流；没有使用空目录跳过声音。Horse 的原版 HoovesStone 和 CanterDirt 均使用真实资源目录。
- `initial` 保存原版新组件的实际瞬态初值，用于验证读档会重置步态、腿角、身体起伏、进食/顶撞和伤色；Spawn 时间保留。服务端独立音效 RNG 持久化是明确联机适配。
- `math.json` 实际调用 Engine.MathUtils.DegToRad 并记录 12 组位模式、Engine SHA 和方法 IL，确认先除 180 再乘 float PI。不得替换成预计算系数或笼统的 to_radians。
- 按有原始模型文件的模板实际检查 Neck 骨骼。数据库引用的 Alpaca / Alpaca_Shorn 在当前原始导入目录无模型文件，neck 保留 null，生产不伪造这两种模型。46 是元数据数量，不能等同于全模板动物已实现。
- 矩阵平移容差 8e-6，相当于世界 y=65 的一个 float ULP；旋转/缩放容差单独为 1e-6。原版与 glam 的仿射累加顺序不同，误差单独报告，不能混作标量位比较。
- 四份夹具在新进程重采比较；不修改旧阶段数值夹具。

```powershell
pwsh -NoProfile -File tools/export_quadruped_reference.ps1 -OutputDirectory target/quadruped-repeat
cargo dev -- --verify-quadruped
```

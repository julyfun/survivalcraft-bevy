# 实际原版生命更新与死亡表现探针

来源为 Windows Survivalcraft 2.4.40.8 原始程序集，执行脚本均不修改方法体。

- `reference.json` / `.gz`：28 组、11,170 帧实际 `ComponentHealth.Update`，并执行真实 `Heal`、`Injure`、死亡时 `KillParticleSystem` 构造、空实体的 `FindComponents<IInventory>`、ValueBar / 覆盖层 / 消息 / `ComponentSpawn.Despawn`。八个逐帧标量按 f32 位比较，另核对原因、死亡时间、站立缓存、粒子系统数量和通知。
- 输入是明确初始化的上一帧身体与生理上下文；不冒称完整玩家控制器或 Body 联动。玩家统计依赖留空，攻击者为空，PainSound 目录为空，故不覆盖击杀经验、统计和实际声音播放。ValueBar 的闪烁计数每次调用前清空，以观察本帧 Flash 请求，未执行 Widget.Update。
- 鱼类使用实际 Bass_Freshwater 模板，原版 CanStrand=false，因此陆上轨迹验证其缺氧，并未触发人为打开的 CanStrand 分支。embedded=true 是该生命内核的参数分支，正式 Body 的冰嵌入尚未实现。
- `presentation.json`：13 组原版 DrawOverlay 的 156 个顶点，4 组原版死亡镜头选位查询，以及实际背包和两层衣物 DropAllItems / Pickables。背包随机流固定 42；衣物按原版每次新建 Random 的方式，在构造前初始化静态 counter=42。另实际调用创造背包的空 DropAllItems，确认不修改物品、不产生掉落且 Rust 不消耗随机流。只移除最外层衣物；不把内层丢失误当成额外掉落。
- 遮罩在真实 CPU 队列构造后、预期 GPU Flush 异常处采样，不能当作原版 GPU 图片。镜头使用明确地形场景；不执行整个 PlayerData FSM、场景准备等待、出生搜索或人物动画。
- 两份 JSON 均由新的独立 PowerShell 进程重采，SHA-256 相同；manifest 记录文件哈希。REA 是独立静态 CIL 证据，运行时证据来自这些实际方法调用。

重采命令：

```powershell
pwsh -NoProfile -File tools/export_health_reference.ps1 -OutputDirectory target/health-reference-repeat
pwsh -NoProfile -File tools/export_health_presentation_reference.ps1 -OutputDirectory target/health-presentation-repeat
cargo dev -- --verify-health
```

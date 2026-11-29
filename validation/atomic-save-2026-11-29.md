# Windows 原子保存的短暂占用恢复

本阶段处理上一阶段实际出现的临时文件 persist AccessDenied。只修改共用文件 IO 适配器 `save.rs`，游戏规则、Core、协议 34、最大格式 7、传输、依赖及 Bevy dev 加速配置保持。客户端仍不写世界状态；世界租约在保存及重试期间继续由原权威持有。移动 UI/触控没有新增。

## 依据与实现

锁定依赖 tempfile 3.27.0 的本机 Windows 实现先设置临时文件属性，再调用 MoveFileExW(REPLACE_EXISTING)；失败会把同一 NamedTempFile 交回调用方。微软文档说明，没有 FILE_SHARE_DELETE 的打开句柄会限制后续删除/改名，直到该句柄关闭；错误 5、32、33 分别表示访问拒绝、共享冲突和锁冲突。[CreateFileW 共享规则](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew)，[系统错误码](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499-)。

原先两个入口都直接 persist 一次。现在 JSON 与字节入口共用替换处理：每次调用先完整写入、flush、sync_all，再尝试替换；只有 Windows 的这三类错误进入最多 500ms 的重试窗口，每次等待不超过 20ms。各次重试沿用同一已写完的临时文件，不重跑序列化或世界逻辑。成功后的常规路径不查询目标元数据；其他平台仍按一次替换处理。

已识别的目录或只读目标立即失败。没有删除旧文件、直接截断写入、清除只读属性或放宽权限的补偿路径。失败诊断保留目标路径、尝试次数、经过时间与原 OS 错误。预算只约束重试窗口，不是对底层系统调用或操作系统调度的硬实时保证；存储 IO 仍同步执行，不宣称已完成后台保存工作线程、断电恢复或目录 fsync 保证。

## 实际验收

三个新增测试全部通过，全量 **193 项通过、零失败、零忽略**，严格全目标 Clippy 和格式检查通过：

- 真正打开不共享删除的 Windows 读取句柄，旧的一次性 persist 稳定返回 OS error 5。分别测试 JSON/字节入口：90ms 后释放句柄，约 107ms 完成完整替换；JSON 序列化器仅被调用一次，临时文件清理。
- 句柄一直保持时约 506ms 返回错误，旧文件原字节保留，未遗留部分临时文件；释放后再次正常保存成功。目录目标保持目录且立即失败。
- 序列化器已经写出部分临时内容后报错，原目标仍保持，临时文件清理，后续正常 JSON/中文数据可读。

最终独立进程套件包含四次当前生产 ServerApp，每次两个真实 TCP 客户端，使用私有预声明课程；Runtime 后只有正常 Input/Save 和外部真实 OS 占用/属性故障，没有修改 Core 或存档 JSON：

| 场景 | 预期和实际结果 |
| --- | --- |
| 80ms 禁止改名的读取句柄 | 释放后收到 Saved，完整存档，退出 0 |
| 220ms 禁止改名的读取句柄 | 同上，完整存档，退出 0 |
| 700ms 持续占用 | 500ms 窗口后明确报错，旧字节在占用期间保持；沿用现有退出错误传播 |
| 只读目标 | 单次尝试即报错，只读属性和旧内容保持 |

同套件另运行一个保留的旧版进程，150ms 占用即复现 OS error 5 和退出失败；再用该旧版实际读取当前成功存档、启动和正常退出，格式继续可读。另一次先行基线探针也复现了相同错误。并不据此确定上一阶段偶发错误来自哪个外部进程，只证明并处理了同类真实替换冲突。

当前二进制 SHA256：`947f47d8e7cc793a5e635becab67209dd3914da779593df0465d5cb3c66a95d3`。保留旧版为 `survivalcraft-bevy-stats-inventory-preview.exe`，SHA256 `794ea4642619001cee21a79ecb08720d332e5aadbb28d639c10f37699670e328`。复现工具 `verify_atomic_save_server.py`、真实句柄工具 `windows_share_lock.py`；机器报告为 `atomic-save-transient-report.json`、`atomic-save-permanent-report.json`、`atomic-save-server-report.json` 和 `atomic-save-audit.json`。

2,356 份既有源夹具、嵌入数据和 validation 证据保持（源/二进制原字节，文本按 Git 换行规范）；普通大陆存档 SHA256 仍为 `799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b`。本阶段没有新的原版玩法移植或 GPU 画面证明，属于服务器/平台存储适配；长期权限错误仍明确失败。下一步继续 CLI 课程的地形绘制暖场与库存/合成剩余交互，整游戏复现仍在进行。

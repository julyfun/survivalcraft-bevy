# macOS 原生开发版

Apple Silicon 客户端使用 Metal，与 Windows 共用游戏逻辑、权威 Core、协议和存档。单人仍在独立线程运行 ServerApp，也可连接独立服务器。本次在 Mac mini M4、10 核 CPU、16 GB 内存、macOS 26.4.1 上实机验证。

需要 Xcode 或 Command Line Tools、项目固定的 Rust 1.97.1，以及导入后的 `assets/imported`。原版资源不随 Git 提供，可从已有的 Windows 开发目录复制。运行已经导入的游戏不需要执行原版 Windows 程序。

在 Mac 终端、项目目录中执行：

```sh
./tools/play.sh
# 可覆盖语言、存档目录；路径可以含空格。
./tools/play.sh --locale en-US --save-dir "/Volumes/YourDisk/game-worlds/manual-home"
```

连接 Windows 独立服务器时，使用服务器可达的地址及端口：

也可正常启动后在 **Play → 加入服务器** 中填写地址和角色名，直接进入服务器当前运行的世界；取消连接返回本地列表。一个服务器实例对应一个存档，由服主选择该存档。

```sh
./tools/play.sh --connect SERVER_IP:40100 --name MacPlayer --play
```

直连时客户端不启动本地服务器，世界与角色状态由远端权威服务器维护。跨公网需先确保网络可达；本次使用两台机器已有的 Tailscale 地址连接。

启动脚本先构建当前源码，启用原有 `dev` 动态链接，再启动按 SHA-256 校验的可执行文件副本，避免占用编译器输出。它设置 Bevy 和 Rust 动态库搜索路径，默认使用中文。存档默认位于 `~/Documents/SurvivalcraftBevy`，可用 `SC_SAVE_DIR` 或 `--save-dir` 覆盖。字体未生成时调用既有导入器，使用 `${PYTHON:-python3}`，需要 Pillow 和 fonttools。

源码放在外置 APFS 卷时，`target/dev` 编译产物也会位于外置盘。还可建立不进 Git 的 `target/macos/build-env.sh`，把工具链、下载缓存和临时文件同样放在外置盘；启动脚本会自动加载它。例如，将下面路径换成实际目录：

```sh
export RUSTUP_HOME="/Volumes/YourDisk/build-cache/rustup"
export CARGO_HOME="/Volumes/YourDisk/build-cache/cargo"
export TMPDIR="/Volumes/YourDisk/build-cache/tmp"
export CARGO_BUILD_JOBS=4
export PYTHON="/path/to/python-with-pillow"
export SC_SAVE_DIR="/Volumes/YourDisk/game-worlds/manual-home"
```

先创建这些目录，并在相同环境下安装固定工具链。不要把现有用户工具链移走；项目可以独立使用外置缓存。当前实机配置保留全局 Rust 环境，使用 4 个构建任务。

这是依赖本地开发动态库和资源目录的开发运行版，尚未制作可独立分发、签名与公证的 `.app`。Metal 诊断没有返回 GPU 耗时时显示 `-`，不会从 FPS 或 CPU 数值推算。

# Survivalcraft Bevy

基于 Bevy 的 Survivalcraft 2.4 移植项目，仍在开发中。世界、移动、背包、战斗和存档由服务器权威管理；单人运行本地 ServerApp，联机连接独立服务器。

## 启动游戏

Windows，在项目目录执行：

```powershell
.\tools\play.ps1
```

macOS：

```sh
./tools/play.sh
```

在 Play 中创建／读取本地世界，或选择“加入服务器”，输入 `IP:端口` 和角色名。首次访问空服的人配置世界，其他人等待；已有世界直接加载。两端使用相同版本。

## 独立服务器

在只开服的机器上编译 `survivalcraft-server`。这个构建不需要渲染、窗口或音频依赖。

```sh
cargo build --release --locked --no-default-features --features server --bin survivalcraft-server
./target/release/survivalcraft-server --server 0.0.0.0:40101 --save-dir /path/to/server-world
```

编译前无需导入素材。运行时需要 `assets/imported/BlocksData.txt` 和 `assets/imported/Database.xml`。可以从已导入素材的机器复制这两个文件，也可以用 `--assets /path/to/assets` 指定包含 `imported` 的目录。

默认的 `survivalcraft-bevy` 二进制同时包含客户端和服务端，现有启动脚本、单人模式及开服命令照常可用。

```sh
cargo dev -- --server 0.0.0.0:40101 --save-dir /path/to/server-world
```

保存目录由服务器管理；同目录重启会读档。客户端只保存重连凭证。换世界前停止服务器，再更换保存目录或使用 `--load-save FILE`。

## 操作

WASD 移动，鼠标转向，空格跳跃，Shift 潜行；左键挖掘／攻击，右键使用。E 合成／背包，C 装备与身体状态，G 调整武器，Esc 暂停。创造模式 F 飞行，空格／Shift 升降。

## 开发

需要 Rust 1.97.1（见 `rust-toolchain.toml`）；macOS 还需要 Xcode Command Line Tools。Bevy 固定版本见 `Cargo.toml`。开发入口使用动态链接以加速增量编译：

```sh
cargo dev
cargo test-dev
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
```

权威模拟、联机和存档验收统一通过测试运行；旧的 `--verify-multiplayer` 等权威验收命令已移出游戏入口。带 `--include-ignored` 的测试需要已导入原版素材。

游戏素材不包含在 Git 中，需要从自己的原版安装导入：

```sh
python -m pip install dnfile Pillow fonttools==4.68.0
python tools/import_content.py /path/to/Survivalcraft.exe
```

首次运行还会按需导入原版字体。已导入的 `assets/imported` 可复制到 macOS。跨平台缓存配置可放在忽略的 `target/macos/build-env.sh`。验收用单独的 `--save-dir`，避免修改正常存档。

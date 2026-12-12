作为 Survivalcraft 老玩家，我长久以来期待的场景就是它能支持远程联机，而大量的玩家自动演化出部落，互相投射弓箭和炸药.

我正在用海量的 token 和积极的 steering 复现完整的 Survivalcraft 原版，花了大半个星期已经基本可玩了. 游戏框架用了我比较喜欢的 bevy ecs，人体工程学很好，并且将会默认支持以下新功能：
- 多人联机和自定义服务器
- 中英文支持
- UI 键位提示
- 全平台支持，包括 web

Let's see current result:

<img src="https://how-to-1258460161.cos.ap-shanghai.myqcloud.com/how-to/20261202194010607.png"/>

## future content

完成首版以后，将有如下更新方向：这些都在服务器设置中可选，原版的风味将可以保留：
- 支持联机语音
- 更好的画质
    - 光追
    - 内置高品质素材包
    - 生成式法线贴图
    - 壮观的落日和闪电
- 超高/超低地形和山脉构成的壮观景象
    - 预制一些地球上存在的地理风貌和建筑
- 添加工业产线
    - 安全区内大范围俯视，传送带和工业流水线
    - 支持全自动农业
    - 任何模式下都支持的编程器，导入模型自动构建
- 添加 NPC 和敌人部落
- 支持捣蛋猪风格的交通工具制作
- 添加更真实的物理
    - 可能会不再允许地形悬空
- 支持疾跑
- 风和暴风雪
- 添加在生成地形上预制的繁华区域作为开放服务器
    - 通过一些“协议”
    - 玩家可以用结构化数据自定义剧情和分享
- 允许更多战斗操作空间
- 提升便利性：
    - 更好容易上手的 UI
    - 类似 MC 的自动合成配方
    - 支持快速安装弓箭和其他远程武器，点击将操作栏中最前面的物资上膛
- 自动切换手柄和键盘
- 支持跨平台和浏览器客户端
- 支持自定义服装
- 全局地图
- 指派村民按照蓝图建造繁荣的城市

site: https://github.com/julyfun/survivalcraft-bevy

## 开发

需要 Rust 1.97.1（见 `rust-toolchain.toml`）；macOS 还需要 Xcode Command Line Tools。Bevy 固定版本见 `Cargo.toml`。首次设置 Git LFS 或跳过 LFS 下载后，请在项目目录运行以下命令。

```sh
git lfs install
git lfs pull
```

```sh
python -m pip install Pillow fonttools==4.68.0
python tools/import_content.py /path/to/Content.pak
```

开发入口使用动态链接以加速增量编译。

```sh
cargo dev
cargo test-dev
cargo test-dev -- --include-ignored
cargo clippy --locked --features dev --target-dir target/dev --all-targets -- -D warnings
```

带 `--include-ignored` 的测试需要已准备好的本地游戏素材。

`tests/fixtures/` 的回归测试样本以 `.json.gz` 存入 Git LFS，Rust 测试直接读取压缩样本。如需查看或编辑本地明文 JSON 副本，可运行 `python tools/fixture_json.py unpack` / `pack`。

桌面启动、Web 打包和 Android 构建共用 `tools/build_assets.py`。发布用字体包含游戏文案、常用中文和拉丁字符，按字符集合及源字体缓存到 `target/fonts`。

## 安卓端

Android 构建需要 SDK、NDK、Java 和 `cargo-apk`。导入素材并设置 `ANDROID_HOME`、`ANDROID_NDK_HOME` 后，使用 ARM64 构建入口。

```sh
rustup target add aarch64-linux-android
sh tools/build_android.sh
adb install -r target/debug/apk/survivalcraft-bevy.apk
```

移动端跑分使用 `sh tools/build_android.sh --profile-apk` 构建独立可调试 APK。128 m 跑分、release 签名和 Perfetto 命令见 [Android 性能对照](docs/android-performance.zh-CN.md#运行对照)。

## web 端

导入素材后，安装 Wasm 目标、与 `Cargo.lock` 匹配的 `wasm-bindgen-cli` 和 WebSocket 网关依赖，再启动网页客户端：

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version 0.2.130
python -m pip install "aiohttp>=3.11,<4" fonttools==4.68.0
python tools/play_web.py
```

已经构建过网页客户端时，可以用 `python tools/play_web.py --serve-only` 启动本地网关。

## 独立服务器

在只开服的机器上编译 `survivalcraft-server`。这个构建不需要渲染、窗口或音频依赖。

```sh
cargo build --release --locked --no-default-features --features server --bin survivalcraft-server
./target/release/survivalcraft-server --server 0.0.0.0:40101 --save-dir /path/to/server-world
```

运行时需要 `assets/imported/BlocksData.txt` 和 `assets/imported/Database.xml`。可以从已导入素材的机器复制这两个文件，也可以用 `--assets /path/to/assets` 指定包含 `imported` 的目录。

当然，默认的 `survivalcraft-bevy` 二进制同时包含客户端和服务端.

```sh
cargo dev -- --server 0.0.0.0:40101 --save-dir /path/to/server-world
```

保存目录由服务器管理；同目录重启会读档。客户端只保存重连凭证。换世界前停止服务器，再更换保存目录或使用 `--load-save FILE`。

我们支持的「多人游戏」可直接加入已开好的预设服务器。网页经同源 WebSocket 网关连接游戏服，角色凭据保存在浏览器中。游戏服继续负责角色、世界和存档.

当前空服建世界需使用客户端。

## 编译后快捷启动

Windows，在项目目录执行：

```powershell
.\tools\play.ps1
```

macOS：

```sh
./tools/play.sh
```

大于 10 KiB（10,240 字节）的二进制文件，只要预计会随 SC 上游同步或本项目更新而修改，就使用 Git LFS，`tests/fixtures/**/*.json.gz` 统一使用 Git LFS。

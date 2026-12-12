# Android 编译、运行和 Profile

构建与真机测试前先运行 `adb devices -l` 确认实机连接，必要时解锁手机并允许 USB 调试（模拟器可能缺少可用的 Vulkan GPU 支持）。

## 构建和运行

在 Mac 仓库根目录用 `git rev-parse HEAD` 和 `git status --short` 核对待测源码，按需同步指定提交或改动，并同步 Git 标签（`git fetch --tags`）以保证版本信息准确。已有 `assets/imported/BlocksData.txt` 即可复用本机素材，否则按 [README](../README.md) 导入。首次准备需要 SDK、NDK、`cargo-apk`（`cargo install cargo-apk --locked`）和带 `fonttools` 的 Python（可用 `PYTHON` 指定）。

```sh
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"
export JAVA_HOME=/opt/homebrew/opt/openjdk/libexec/openjdk.jdk/Contents/Home
export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
rustup target add aarch64-linux-android

# 本地 release 测试沿用 Android 调试签名，覆盖安装需要签名一致。
export CARGO_APK_RELEASE_KEYSTORE="$HOME/.android/debug.keystore"
export CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android
sh tools/build_android.sh --release

serial=<DEVICE_SERIAL>
adb -s "$serial" install -r "${CARGO_TARGET_DIR:-target}/release/apk/survivalcraft-bevy.apk"
adb -s "$serial" shell am start -W -n rust.survivalcraft_bevy/android.app.NativeActivity
```

普通包先验收首页和进世界，再用 **128 m** 视距检查待测改动。启动失败时看 `adb -s "$serial" logcat -d -s RustStdoutStderr AndroidRuntime`。可去掉 `--release` 构建 debug 版，APK 在 `debug/apk/` 下。也可打包后把 APK 传到有 USB 设备的主机安装。

## 跑分和 Perfetto

`--profile-apk` 启用 `android-profile`，生成独立、可 `run-as` 的跑分包。沿用上面的构建与签名环境。

```sh
sh tools/build_android.sh --profile-apk --release
adb -s "$serial" install -r "${CARGO_TARGET_DIR:-target/android-profile}/release/apk/survivalcraft-bevy-profile.apk"
"${PYTHON:-python3}" tools/profile_android.py --serial "$serial" \
  --snapshot target/fps/world1-day.tar --output target/fps/k70-128m-01 \
  --view-distance 128 --duration 30 --hold-key W --jump-interval 1.2 \
  --screenshots --trace 15 --trace-during --variants fifo2-aa1-android-default
```

- 快照复用同一个 tar。若文件还没有，先用支持 `run-as` 的普通 debug 包建立并保存测试世界 `World1`，保存一次设置。脚本首次运行会导出 `files/Worlds/World1` 和 `files/config`。输出目录每轮取新名字，脚本会停止设备上的 Survivalcraft 进程并恢复跑分包内的测试存档。
- A/B 固定存档、路线、视距、3D 分辨率和刷新率。输出目录包含 JSON、截图和 `.perfetto-trace`，重点看实际刷新率、呈现 FPS、P95/P99 和温度。 [更多跑分选项](android-performance.zh-CN.md#运行对照)
- 通用内存采样用 `adb -s "$serial" shell dumpsys meminfo -d rust.survivalcraft_bevy`，比较同启动时长和同画面下的 PSS、RSS 和 Native Heap。需要首页的原生堆调用栈时，把同一份普通 release `.so` 打进独立可调试包，用 `android.heapprofd` 采样并保留未 strip 的 `.so` 做符号化。 [Perfetto 原生堆采样](https://perfetto.dev/docs/data-sources/native-heap-profiler)

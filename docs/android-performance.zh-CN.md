# Android 性能对照

## 运行对照

构建环境和设备连接见 [Android 编译、运行和 Profile](android.zh-CN.md)。`--profile-apk` 启用 `android-profile`，并将打包元数据设为独立的可调试包 `rust.survivalcraft_bevy_fps_test`。Release 对照用 Android 调试密钥签名。

```shell
CARGO_APK_RELEASE_KEYSTORE="$HOME/.android/debug.keystore" \
  CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android \
  sh tools/build_android.sh --profile-apk --release
adb install -r target/android-profile/release/apk/survivalcraft-bevy-profile.apk
```

装好分析用 APK 后，指定专用快照和各轮输出目录。首次运行可从支持 `run-as` 的常规 Bevy 包读取 `World1` 和配置，后续复用指定 tar。连接多台设备时，给 `adb` 加 `-s`，给跑分脚本加 `--serial`。`--trace` 默认在帧率采样后单独录制 Perfetto。需要将帧和内部阶段对齐时加 `--trace-during`，并在各对照使用相同的 trace 设置。安装 Python `perfetto` 包后可加 `--summarize-traces`。

```shell
python tools/profile_android.py --snapshot target/fps/world1-day.tar \
  --output target/fps/moving-128m-90 --view-distance 128 --downscale 90 \
  --duration 60 --hold-key W --jump-interval 1.2 --screenshots --variants fifo2-aa1-fast
```

测试 GPU 诊断时，请使用已开启性能显示的快照：

```shell
python tools/profile_android.py --snapshot target/fps/world1-day.tar \
  --output target/fps/gpu-diagnostics-128m --view-distance 128 --warmup 16 --rest 30 \
  --duration 30 --hold-key W --jump-interval 1.2 --screenshots --trace-during --trace 15 --summarize-traces \
  --variants fifo2-aa1-gpu-full fifo2-aa1-gpu-sampled fifo2-aa1-gpu-full
```

GPU 像素负载探针可加 `--downscale 70`，用 Android 的应用级缓冲缩放设置，结束后还原。`--hold-key W --jump-interval 1.2` 持续前进并每约 1.2 秒按一次跳跃。也可用 `--swipe X0 Y0 X1 Y1` 拖动左下移动区。单独录制移动 trace 时会再次恢复快照并重放输入。

"""Package the NativeActivity library and Java input bar with the same signing key."""

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]


def build(args, name="survivalcraft-bevy"):
    os.chdir(ROOT)
    parser = argparse.ArgumentParser(add_help=False, allow_abbrev=False)
    parser.add_argument("-r", "--release", action="store_true")
    parser.add_argument("--profile", default="dev")
    parser.add_argument("--target-dir", type=Path, default=os.getenv("CARGO_TARGET_DIR", "target"))
    opts, _ = parser.parse_known_args(args)
    profile = "release" if opts.release else opts.profile
    out = opts.target_dir.resolve() / ("debug" if profile == "dev" else profile) / "apk"
    sdk = Path(os.getenv("ANDROID_HOME") or os.environ["ANDROID_SDK_ROOT"])
    tools = max((p for p in (sdk / "build-tools").iterdir() if (p / "lib/d8.jar").exists()),
                key=lambda p: tuple(map(int, p.name.split("-")[0].split("."))))
    env = os.environ.copy()
    if "JAVA_HOME" in env:
        env["PATH"] = str(Path(env["JAVA_HOME"]) / "bin") + os.pathsep + env["PATH"]

    def run(*cmd):
        subprocess.run(cmd, env=env, check=True)

    run("cargo", "apk", "build", "--lib", "--target", "aarch64-linux-android", *args)
    # Let cargo-apk generate the debug key on first use.
    key = "CARGO_APK_" + profile.upper().replace("-", "_") + "_KEYSTORE"
    if profile == "dev":
        home = Path(env.get("ANDROID_USER_HOME", Path.home() / ".android"))
        env.setdefault(key, str(home / "debug.keystore"))
        env.setdefault(key + "_PASSWORD", "android")
    manifest = ET.parse(out / "AndroidManifest.xml")
    android = "{http://schemas.android.com/apk/res/android}"
    if manifest.find("application").get(android + "hasCode") != "true":
        raise RuntimeError("NativeActivity needs android:hasCode=true for the input bar")
    sdk_info = manifest.find("uses-sdk")
    jar = sdk / "platforms" / ("android-" + sdk_info.get(android + "targetSdkVersion")) / "android.jar"
    with tempfile.TemporaryDirectory(dir=out) as temp:
        work = Path(temp)
        run("javac", "--release", "8", "-classpath", jar, "-d", work,
            ROOT / "android/java/sc/ui/TextDialog.java")
        run(tools / "d8", "--lib", jar, "--min-api", sdk_info.get(android + "minSdkVersion"),
            "--output", work, *work.rglob("*.class"))
        unsigned = out / (name + "-unaligned.apk")
        with ZipFile(unsigned, "a") as archive:
            archive.write(work / "classes.dex", "classes.dex")
        apk = out / (name + ".apk")
        run(tools / "zipalign", "-P", "16", "4", unsigned, work / "aligned.apk")
        run(tools / "apksigner", "sign", "--ks", env[key], "--ks-pass", "env:" + key + "_PASSWORD",
            "--out", apk, work / "aligned.apk")
        run(tools / "apksigner", "verify", apk)
        run(tools / "zipalign", "-c", "-P", "16", "4", apk)


if __name__ == "__main__":
    build(sys.argv[1:])

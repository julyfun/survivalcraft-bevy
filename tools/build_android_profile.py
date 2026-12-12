"""Build a debuggable profile APK using cargo-apk's manifest metadata."""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]


def main(args):
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    # Cargo resolves file paths relative to the generated manifest.
    manifest = re.sub(
        r'\b(path|assets|resources) = "([^"]+)"',
        lambda match: f"{match[1]} = {json.dumps((ROOT / match[2]).as_posix())}",
        manifest,
    )
    manifest = manifest.replace(
        "[package.metadata.android]\n",
        '[package.metadata.android]\npackage = "rust.survivalcraft_bevy_fps_test"\n'
        'apk_name = "survivalcraft-bevy-profile"\n',
    ).replace(
        "[package.metadata.android.application]\n",
        '[package.metadata.android.application]\ndebuggable = true\nlabel = "SCB FPS Test"\n',
    )
    env = os.environ.copy()
    env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target" / "android-profile"))
    with tempfile.TemporaryDirectory(prefix="scb-android-profile-") as temporary:
        path = Path(temporary) / "Cargo.toml"
        path.write_text(manifest, encoding="utf-8")
        shutil.copyfile(ROOT / "Cargo.lock", path.with_name("Cargo.lock"))
        # The client embeds some reference fixtures via CARGO_MANIFEST_DIR.
        fixtures = path.parent / "tests" / "fixtures"
        fixtures.parent.mkdir()
        source = ROOT / "tests" / "fixtures"
        try:
            fixtures.symlink_to(source, target_is_directory=True)
        except OSError:
            shutil.copytree(source, fixtures)
        return subprocess.call(
            ["cargo", "apk", "build", "--manifest-path", str(path), "--lib",
             "--target", "aarch64-linux-android", "--features", "android-profile", *args],
            cwd=ROOT,
            env=env,
        )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

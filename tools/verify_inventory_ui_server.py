"""Run existing slot/crafting/furnace assertions against fresh production TCP servers."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from protocol_version import VERSION

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--binary", type=Path, required=True)
args = parser.parse_args()
exe = args.binary.resolve()
os.chdir(ROOT)
env = os.environ.copy()
rustup = shutil.which("rustup") or str(Path.home() / ".cargo/bin/rustup.exe")
rust_bin = Path(subprocess.check_output([rustup, "which", "rustc"], text=True).strip()).parent
env["PATH"] = os.pathsep.join([str(exe.parent / "deps"), str(rust_bin), env["PATH"]])

for index, kind in enumerate(["inventory", "crafting", "furnace"]):
    directory = ROOT / f"target/inventory-ui-{kind}-tcp"
    directory.mkdir(exist_ok=True)
    output = ROOT / f"validation/inventory-ui-{kind}-server-probe.json"
    address = f"127.0.0.1:{33180 + index}"
    save = directory / f"survival-{kind}-course-42.server.json"
    log_path = ROOT / f"target/inventory-ui-{kind}-tcp.log"
    with log_path.open("wb") as log:
        server = subprocess.Popen(
            [str(exe), "--server", address, "--server-ticks",
             "1200" if kind == "furnace" else "300", f"--{kind}-course",
             "--save-dir", str(directory), "--locale", "zh-CN"],
            env=env, stdout=log, stderr=subprocess.STDOUT,
        )
        try:
            # Wait for this process, so a previous course save cannot supply stale credentials.
            deadline = time.monotonic() + 10
            while "Authoritative server listening" not in log_path.read_text(encoding="utf8", errors="replace"):
                assert server.poll() is None and time.monotonic() < deadline, "Server startup failed"
                time.sleep(.05)
            subprocess.run(
                [sys.executable, f"tools/verify_{kind}_server.py", "--address", address,
                 "--save", str(save), "--output", str(output)],
                check=True, timeout=50, env=env,
            )
            report = json.loads(output.read_bytes())
            assert report["protocol"] == VERSION
            report.update(binary=exe.name, locale_argument="zh-CN",
                          headless_server_initializes_no_window_or_fonts=True)
            output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
            assert server.wait(timeout=45) == 0
        finally:
            if server.poll() is None:
                server.terminate()
                server.wait(timeout=10)
    print(kind + " independent TCP and server exit passed", flush=True)

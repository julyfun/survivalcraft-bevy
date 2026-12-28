"""Run python tools/settlement.py to build the offline settlement atlas."""
import base64
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
WASM = "wasm32-unknown-unknown"


def main():
    out = TARGET / "settlement"
    subprocess.run([
        "cargo", "build", "--locked", "-p", "sc-world", "--example", "settlement",
        "--target", WASM, "--features", "getrandom/wasm_js", "--target-dir", TARGET / "wasm",
    ], cwd=ROOT, env={**os.environ, "CARGO_PROFILE_DEV_OPT_LEVEL": "3"}, check=True)
    subprocess.run([
        "wasm-bindgen", "--target", "no-modules", "--remove-name-section", "--out-dir", out,
        TARGET / "wasm" / WASM / "debug/examples/settlement.wasm",
    ], check=True)
    code = (out / "settlement.js").read_text(encoding="utf-8")
    data = base64.b64encode((out / "settlement_bg.wasm").read_bytes()).decode()
    html = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    flight = Path(__file__).with_name("settlement_flight.js").read_text(encoding="utf-8")
    atlas = (ROOT / "assets/imported/Textures/Blocks.png").read_bytes()
    html = html.replace("/* FLIGHT */", flight).replace("__BLOCKS__", base64.b64encode(atlas).decode())
    page = TARGET / "settlement.html"
    page.write_text(html.replace("/* BINDINGS */", code).replace("__WASM__", data), encoding="utf-8")
    print(page)


if __name__ == "__main__":
    main()

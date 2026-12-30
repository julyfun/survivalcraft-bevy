"""Build the standalone art viewer with imported content and Pillow.

npm install --prefix target/protocol-art --no-save three@0.180.0 esbuild@0.28.2
python tools/protocol_art/build.py
"""

import base64
import gzip
import json
import struct
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUTPUT = ROOT / "target/protocol-art"
sys.path.insert(0, str(HERE.parent))
from avatar_motion import avatar


def models(name, wanted):
    """Extract the first draw pose from each requested DB24 entry."""
    with gzip.open(ROOT / f"data/{name}.bin.gz") as stream:
        def read(fmt):
            record = struct.Struct("<" + fmt)
            return record.unpack(stream.read(record.size))

        magic, count, items = read("8sII")
        if magic != b"DB24\x02\0\0\0":
            raise ValueError(f"Unsupported draw catalog {name}")
        geometry = []
        for _ in range(count):
            stream.read(read("H")[0])
            vertices, indices = read("II")
            geometry.append((stream.tell(), vertices, indices))
            stream.seek(vertices * 24 + indices * 4, 1)
        poses = {value: first for value, first, *_ in (read("8I14f") for _ in range(items))}
        for value in wanted:
            offset, vertices, indices = geometry[poses[value]]
            stream.seek(offset)
            points = [read("5f4B") for _ in range(vertices)]
            yield value, (points, read(f"{indices}I"))


def build():
    weapons = dict(models("draw-models24", [191, 192, 200, 212, 192 | (5 << 14)]))
    weapons.update(models("weapon-draw24", [200 | (15 << 14)]))

    def texture(name):
        path = ROOT / f"assets/imported/Textures/{name}.png"
        return base64.b64encode(path.read_bytes()).decode()

    assets = dict(avatar=avatar(), weapons=weapons, atlas=texture("Blocks"), clouds=texture("Clouds"))
    OUTPUT.mkdir(parents=True, exist_ok=True)
    bundle = subprocess.check_output(
        ["node", "-e", """
        const {buildSync} = require('esbuild')
        const result = buildSync({
            entryPoints: [process.argv[1]], bundle: true, write: false, minify: true,
            legalComments: 'inline', nodePaths: [process.cwd() + '/node_modules'],
        })
        process.stdout.write(result.outputFiles[0].contents)
        """, str(HERE / "main.js")],
        cwd=OUTPUT,
    ).decode()
    license_text = (OUTPUT / "node_modules/three/LICENSE").read_text(encoding="utf-8")
    page = (HERE / "index.html").read_text(encoding="utf-8")
    page = page.replace("/*BUNDLE*/", f"/* {license_text} */\n{bundle}")
    path = OUTPUT / "Protocol.html"
    path.write_text(page.replace("/*ASSETS*/", json.dumps(assets, separators=(",", ":"))), encoding="utf-8")
    print(path)


if __name__ == "__main__":
    build()

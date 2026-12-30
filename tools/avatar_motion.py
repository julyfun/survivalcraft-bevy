"""Build a self-contained motion study from the imported avatar. Requires Pillow."""

import base64
import gzip
import json
import re
from pathlib import Path

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]


def avatar():
    with gzip.open(ROOT / "data/clothing-geometry24.json.gz") as stream:
        geometry = json.load(stream)
    model = geometry["models"][0]
    textures = ROOT / "assets/imported/Textures"
    skin = Image.open(textures / "Creatures/HumanMale1.png").convert("RGBA")
    for name, dye in [("CottonPants", 11), ("LeatherBoots", 0), ("CottonShirt", 9)]:
        image = Image.open(textures / f"Clothing/{name}.png").convert("RGBA")
        tint = Image.new("RGBA", skin.size, tuple(geometry["fabric"][dye]))
        skin.alpha_composite(ImageChops.multiply(image, tint))

    # Add cross sections for smooth bends on the otherwise rigid limbs.
    def clip(face, height, sign):
        result = []
        for a, b in zip(face, face[1:] + face[:1]):
            if sign * (a[1] - height) >= 0:
                result.append(a)
            if (a[1] - height) * (b[1] - height) < 0:
                t = (height - a[1]) / (b[1] - a[1])
                result.append([x + (y - x) * t for x, y in zip(a, b)])
        return result

    # Match the base layer's index ranges in clothing_view::RIG_LAYERS.
    mesh = {}
    indices = iter(model["indices"])
    for part, count in [("arm1", 60), ("head", 96), ("leg1", 72),
                        ("leg0", 72), ("arm0", 60), ("body", 192)]:
        cuts = {"arm": [0.91, 0.97, 1.03], "leg": [0.08, 0.14, 0.30, 0.36, 0.42]}
        levels = [-1, *cuts.get(part[:3], []), 2]
        vertices, faces = {}, []
        for _ in range(count // 3):
            tri = [model["vertices"][next(indices)] for _ in range(3)]
            for low, high in zip(levels, levels[1:]):
                face = clip(clip(tri, low, 1), high, -1)
                ids = []
                for x, y, z, *_, u, v in face:
                    key = tuple(round(n, 6) for n in (x, y, -z, u, v))
                    ids.append(vertices.setdefault(key, len(vertices)))
                for i in range(2, len(ids)):
                    faces.extend((ids[0], ids[i - 1], ids[i]))
        mesh[part] = [list(vertices), faces]
    assert next(indices, None) is None
    source = (ROOT / "crates/sc-world/src/locomotion.rs").read_text(encoding="utf8")
    sizes = dict(re.findall(r"pub const (WIDTH|HEIGHT): f32 = ([\d.]+);", source))
    return dict(mesh=mesh, size=skin.width, pixels=base64.b64encode(skin.tobytes()).decode(),
                width=float(sizes["WIDTH"]), height=float(sizes["HEIGHT"]))


if __name__ == "__main__":
    page = Path(__file__).with_suffix(".html").read_text(encoding="utf8")
    output = ROOT / "target/avatar-motion.html"
    output.parent.mkdir(exist_ok=True)
    output.write_text(page.replace("/*AVATAR*/{}", json.dumps(avatar(), separators=(",", ":"))),
                      encoding="utf8")
    print(output)

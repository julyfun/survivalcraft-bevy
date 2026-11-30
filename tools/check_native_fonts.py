"""Verify native Pericles glyph pixels and advances against the imported originals."""
import hashlib
import io
import json
from pathlib import Path

from fontTools.ttLib import TTFont
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
directory = ROOT / "assets/imported/Fonts"
reports = []
for size in (12, 18, 24, 32):
    stem = directory / f"Pericles{size}"
    source = json.loads(stem.with_suffix(".font.json").read_bytes())
    assert hashlib.sha256(stem.with_suffix(".bin").read_bytes()).hexdigest() == source["source_sha256"]
    atlas = Image.open(stem.with_suffix(".png")).convert("RGBA")
    font = TTFont(stem.with_suffix(".ttf"))
    cmap = font.getBestCmap()
    assert set(cmap) == {ord(g["code"]) for g in source["glyphs"]}
    strike = font["sbix"].strikes[round(size / source["scale"])]
    factor = source["scale"] / size * font["head"].unitsPerEm
    pixels = 0
    for g in source["glyphs"]:
        name = cmap[ord(g["code"])]
        assert font["hmtx"].metrics[name][0] == round((g["width"] + source["spacing"][0]) * factor)
        actual = strike.glyphs[name]
        if g["uv1"] == g["uv2"]:
            assert not actual.imageData
            continue
        box = (int(g["uv1"][0] * atlas.width), int(g["uv1"][1] * atlas.height),
               round(g["uv2"][0] * atlas.width + .5), round(g["uv2"][1] * atlas.height + .5))
        expected = atlas.crop(box).getchannel("A")
        image = Image.open(io.BytesIO(actual.imageData)).convert("RGBA")
        assert image.size == expected.size
        assert image.getchannel("A").tobytes() == expected.tobytes(), (size, g["code"])
        assert image.getchannel("R").getextrema() == (255, 255)
        pixels += image.width * image.height
    reports.append(dict(size=size, glyphs=len(cmap), original_alpha_pixels=pixels,
                        sha256=hashlib.sha256(stem.with_suffix(".ttf").read_bytes()).hexdigest()))
print(json.dumps(reports, indent=2))

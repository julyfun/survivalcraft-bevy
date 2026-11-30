"""Wrap original Pericles bitmap glyphs in native sbix fonts without redrawing them."""
import argparse
import io
import json
from pathlib import Path
from PIL import Image
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.sbixStrike import Strike
from fontTools.ttLib.tables.sbixGlyph import Glyph
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0

def build(directory: Path, size: int):
    metadata = directory / f"Pericles{size}.font.json"
    if not metadata.exists():
        from import_font import export
        export(directory / f"Pericles{size}.bin")
    data = json.loads(metadata.read_bytes())
    by_char = {g["code"]: g for g in data["glyphs"]}
    names = {c: f"u{ord(c):04X}" for c in sorted(by_char)}
    order = [".notdef", *names.values()]
    upem = 1024
    factor = data["scale"] / size * upem
    atlas = Image.open(directory / f"Pericles{size}.png").convert("RGBA")
    # Capitals sit on a common baseline in the original pixel metrics.
    capital = by_char["H"]
    baseline = round(capital["offset"][1] + (capital["uv2"][1] - capital["uv1"][1]) * data["texture_height"])
    fb = FontBuilder(upem, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({ord(c): name for c, name in names.items()})
    fb.setupGlyf({name: TTGlyphPen(None).glyph() for name in order})
    metrics = {".notdef": (round(by_char[data["fallback"]]["width"] * factor), 0)}
    metrics.update({names[c]: (round((g["width"] + data["spacing"][0]) * factor), round(g["offset"][0] * factor)) for c, g in by_char.items()})
    fb.setupHorizontalMetrics(metrics)
    ascent, descent = round(baseline * factor), -round((data["height"] - baseline) * factor)
    fb.setupHorizontalHeader(ascent=ascent, descent=descent, lineGap=0)
    fb.setupNameTable({"familyName": f"Survivalcraft Pericles {size}", "styleName": "Regular",
                      "uniqueFontIdentifier": f"SC-Pericles-Bitmap-{size}-1", "fullName": f"Survivalcraft Pericles {size}",
                      "psName": f"SCPericles{size}", "version": "Version 1.0"})
    fb.setupOS2(sTypoAscender=ascent, sTypoDescender=descent, sTypoLineGap=0,
                usWinAscent=ascent, usWinDescent=-descent)
    fb.setupPost()
    strike = Strike(ppem=round(size / data["scale"]), resolution=72)
    glyphs = {".notdef": by_char[data["fallback"]], **{names[c]: g for c, g in by_char.items()}}
    for name, g in glyphs.items():
        if g["uv1"] == g["uv2"]:
            strike.glyphs[name] = Glyph(glyphName=name)
            continue
        box = (int(g["uv1"][0] * atlas.width), int(g["uv1"][1] * atlas.height),
               round(g["uv2"][0] * atlas.width + .5), round(g["uv2"][1] * atlas.height + .5))
        glyph = atlas.crop(box)
        # The source is premultiplied white; native text expects straight alpha.
        alpha = glyph.getchannel("A")
        glyph = Image.new("RGBA", glyph.size, (255, 255, 255, 0)); glyph.putalpha(alpha)
        png = io.BytesIO(); glyph.save(png, format="PNG")
        strike.glyphs[name] = Glyph(glyphName=name, graphicType="png ", imageData=png.getvalue(),
            originOffsetX=round(g["offset"][0]), originOffsetY=round(baseline - g["offset"][1] - glyph.height))
    bitmap = newTable("sbix"); bitmap.version = 1; bitmap.flags = 1; bitmap.strikes = {strike.ppem: strike}
    fb.font["sbix"] = bitmap
    kern = newTable("kern"); kern.version = 0
    table = KernTable_format_0(); table.version = 0; table.coverage = 1
    table.kernTable = {(names[chr(a)], names[chr(b)]): -round((v if v < 32768 else v - 65536) * factor)
                       for a, b, v in data["kernings"] if chr(a) in names and chr(b) in names}
    kern.kernTables = [table]; fb.font["kern"] = kern
    fb.font.recalcTimestamp = False
    fb.font["head"].created = fb.font["head"].modified = 2082844800
    destination = directory / f"Pericles{size}.ttf"
    fb.font.save(destination)
    return {"size": size, "glyphs": len(by_char), "ppem": strike.ppem, "bytes": destination.stat().st_size}

def build_all(directory: Path):
    return [build(directory, size) for size in (12, 18, 24, 32)]

if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--directory", type=Path, default=Path(__file__).resolve().parents[1] / "assets/imported/Fonts")
    print(json.dumps(build_all(p.parse_args().directory)))

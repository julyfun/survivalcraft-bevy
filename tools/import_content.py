"""Import game assets from a local Content.pak package."""
import argparse
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import struct
import wave

from PIL import Image
from model import glb


def hash32(value):
    value = ((value ^ (value >> 16)) * 2146121005) & 0xffffffff
    value = ((value ^ (value >> 15)) * 2221713035) & 0xffffffff
    return value ^ (value >> 16)


def rotate(value, count):
    return ((value << count) | (value >> (32 - count))) & 0xffffffff


def directory_pad():
    # Content padding uses the game PRNG stream.
    alphabet = b"0123456789abdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
    a, b = hash32(9217), hash32(9218)
    result = bytearray()
    for _ in range(229):
        sample = (rotate((a * 0x9e3779bb) & 0xffffffff, 5) * 5) & 0x7fffffff
        result.append(alphabet[sample * len(alphabet) >> 31])
        b ^= a
        a = (rotate(a, 26) ^ b ^ (b << 9)) & 0xffffffff
        b = rotate(b, 13)
    return result


def string(stream):
    size = 0
    for shift in range(0, 35, 7):
        value = stream.read(1)
        if not value:
            break
        size |= (value[0] & 127) << shift
        if value[0] < 128:
            data = stream.read(size)
            if len(data) != size:
                break
            return data.decode("utf-8")
    raise ValueError("Incomplete package string")


def content_bytes(path):
    if path.suffix.lower() != ".pak":
        raise ValueError("Expected a .pak content package")
    return path.read_bytes()


def convert(kind, data):
    if kind in {"System.String", "System.Xml.Linq.XElement"}:
        return (".txt" if kind == "System.String" else ".xml"), string(io.BytesIO(data)).encode()
    if kind == "Engine.Graphics.Texture2D" and data[2:7] == b"\0RAW\0":
        width, height = struct.unpack_from("<HH", data, 7)
        image = Image.frombytes("RGBA", (width, height), data[11:11 + 4 * width * height])
        result = io.BytesIO()
        image.save(result, format="PNG")
        return ".png", result.getvalue()
    if kind == "Engine.Media.StreamingSource" and data.startswith(b"OggS"):
        return ".ogg", data
    if kind == "Engine.Audio.SoundBuffer" and data[:2] == b"\0\0":
        channels, rate, count = struct.unpack_from("<iii", data, 2)
        if count == len(data) - 14:
            result = io.BytesIO()
            with wave.open(result, "wb") as audio:
                audio.setparams((channels, 2, rate, 0, "NONE", ""))
                audio.writeframes(data[14:])
            return ".wav", result.getvalue()
    return ".bin", data


def normalize_ui_atlas(atlas_png, atlas_txt):
    """Un-premultiply the UI atlas for Bevy straight-alpha blending and unify *_Pressed highlight fill."""
    if not atlas_png.is_file():
        return
    image = Image.open(atlas_png).convert("RGBA")
    px = image.load()
    width, height = image.size
    if atlas_txt.is_file():
        for line in atlas_txt.read_text(encoding="utf-8").splitlines():
            parts = line.split()
            if len(parts) < 5 or not parts[0].endswith("_Pressed"):
                continue
            x0, y0, w, h = map(int, parts[1:5])
            dim = next(
                (
                    px[x, y][0]
                    for y in range(y0, min(y0 + h, height))
                    for x in range(x0, min(x0 + w, width))
                    if px[x, y][3] == 128 and px[x, y][0] == px[x, y][1] == px[x, y][2] in (63, 95)
                ),
                None,
            )
            if dim is None:
                continue
            for y in range(y0, min(y0 + h, height)):
                for x in range(x0, min(x0 + w, width)):
                    r, g, b, a = px[x, y]
                    if 128 <= a < 255 and max(r, g, b) - min(r, g, b) <= 2:
                        t = (a - 128) / 127.0
                        expected = dim + t * (255 - dim)
                        if abs(r - expected) <= 3:
                            na = round(192 + t * 63)
                            nv = round(144 + t * 111)
                            px[x, y] = (nv, nv, nv, na)
    for y in range(height):
        for x in range(width):
            r, g, b, a = px[x, y]
            if 0 < a < 255:
                px[x, y] = (
                    min(255, round(r * 255 / a)),
                    min(255, round(g * 255 / a)),
                    min(255, round(b * 255 / a)),
                    a,
                )
    image.save(atlas_png, format="PNG")


def unpack(source, output):
    data = content_bytes(source)
    if data[:4] != b"PK2\0":
        raise ValueError("Expected PK2 content")
    pad = directory_pad()
    def decode(start, end):
        return bytes(data[i] ^ pad[i % len(pad)] for i in range(start, end))
    base, count = struct.unpack("<qi", decode(4, 16))
    if not (16 <= base <= len(data) and 0 <= count <= (base - 16) // 18):
        raise ValueError("Invalid PK2 directory")
    directory = io.BytesIO(decode(16, base))
    mask = bytes(i ^ 63 for i in range(256))
    records = []
    for _ in range(count):
        name, kind = string(directory), string(directory)
        offset, length = struct.unpack("<qq", directory.read(16))
        if offset < 0 or length < 0 or base + offset + length > len(data):
            raise ValueError(f"Invalid extent for {name}")
        path = PurePosixPath(name)
        if path.is_absolute() or ".." in path.parts or "\\" in name or ":" in name:
            raise ValueError(f"Invalid asset name {name}")
        raw = data[base + offset:base + offset + length].translate(mask)
        ext, payload = convert(kind, raw)
        dest = output / (name + ext)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(payload)
        records.append(dict(name=name, type=kind, file=name + ext, bytes=length,
                            sha256=hashlib.sha256(raw).hexdigest()))
    for entry in records:
        if entry["type"] == "Engine.Media.BitmapFont":
            from import_font import export
            export(output / entry["file"])
        if entry["type"] != "Engine.Graphics.Model":
            continue
        model = output / entry["file"]
        skins = output / "Textures/Creatures"
        skin_name = {"HumanMale":"HumanMale1","HumanFemale":"HumanFemale1","Cow": "Cow_Brown", "Bull": "Bull_Brown", "Horse": "Horse_Bay"}.get(model.stem, model.stem)
        skin = skins / (skin_name + ".png")
        if model.stem == "IntroShip":
            skin = output / "Textures/IntroShip.png"
        dest = model.with_suffix(".glb")
        dest.write_bytes(glb(model.read_bytes(), string, skin.read_bytes() if skin.is_file() else None))
        entry["gltf"] = dest.relative_to(output).as_posix()
    normalize_ui_atlas(output / "Atlases/AtlasTexture.png", output / "Atlases/Atlas.txt")
    (output / "catalog.json").write_text(json.dumps(records, indent=2), encoding="utf-8")
    print(f"Imported {count} entries to {output}")


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("source", type=Path)
    args.add_argument("--output", type=Path, default=Path(__file__).resolve().parents[1] / "assets/imported")
    options = args.parse_args()
    unpack(options.source, options.output)

"""Stage runtime resources using a cached, reproducible UI font subset."""

import argparse
import hashlib
from io import BytesIO
from pathlib import Path
import shutil
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PERICLES = Path("fonts/Pericles/Pericles-W03-Regular-v3.ttf")
XIAOLAI = Path("fonts/Xiaolai")
FONT = "Xiaolai-Regular.ttf"
LFS_POINTER = b"version https://git-lfs.github.com/spec/v1"


def subset_font(assets):
    import fontTools
    from fontTools import subset
    from fontTools.ttLib import TTFont

    source = (assets / XIAOLAI / FONT).read_bytes()
    required = {
        ord(char)
        for path in (assets / "locales").glob("*/*.ftl")
        for char in path.read_text(encoding="utf-8")
        if not char.isspace()
    }
    # Keep common Chinese names and Latin text usable in offline worlds.
    names = {
        ord(char)
        for row in range(0xA1, 0xF8)
        for column in range(0xA1, 0xFF)
        for char in bytes((row, column)).decode("gb2312", errors="ignore")
    }
    points = required | names | set(range(0x20, 0x250))
    key = hashlib.sha256(source)
    key.update(fontTools.__version__.encode("ascii"))
    key.update("".join(map(chr, sorted(required))).encode("utf-8"))
    key.update(b"\0")
    key.update("".join(map(chr, sorted(points))).encode("utf-8"))
    key.update(Path(__file__).read_bytes().replace(b"\r\n", b"\n"))
    cached = ROOT / "target" / "fonts" / f"{key.hexdigest()}.ttf"
    if not cached.is_file():
        cached.parent.mkdir(parents=True, exist_ok=True)
        with TTFont(BytesIO(source), recalcTimestamp=False) as font:
            available = set(font.getBestCmap())
            missing = required - available
            if missing:
                raise ValueError(f"{FONT} lacks: {', '.join(f'U+{cp:04X}' for cp in sorted(missing))}")
            cutter = subset.Subsetter()
            cutter.populate(unicodes=points & available)
            cutter.subset(font)
            with tempfile.TemporaryDirectory(dir=cached.parent) as temporary:
                generated = Path(temporary) / FONT
                font.save(generated)
                generated.replace(cached)
    return cached


def copy_changed(source, destination):
    source, destination = Path(source), Path(destination)
    if destination.is_file():
        original, staged = source.stat(), destination.stat()
        if (original.st_size, original.st_mtime_ns) == (staged.st_size, staged.st_mtime_ns):
            return destination
    return shutil.copy2(source, destination)


def stage_assets(assets, destination, *, imported):
    lfs_checks = [assets / PERICLES, assets / XIAOLAI / FONT, assets / "baked/bestiary_thumbs.png"]
    packs = assets / "packs"
    if imported and packs.is_dir():
        lfs_checks.extend(
            p for p in packs.rglob("*") if p.is_file() and p.suffix.lower() in {".png", ".glb", ".wav", ".ogg"}
        )
    for path in lfs_checks:
        with path.open("rb") as source:
            if source.read(len(LFS_POINTER)) == LFS_POINTER:
                raise ValueError(f"{path} is a Git LFS pointer. Run git lfs pull and rebuild.")
    font = subset_font(assets)
    groups = ("baked", "config", "locales", "shaders", "ui", PERICLES.parent)
    if imported:
        if not (assets / "imported/BlocksData.txt").is_file():
            raise FileNotFoundError("Import Survivalcraft assets before staging a native build")
        groups += ("imported",)
        if packs.is_dir():
            groups += ("packs",)
    for group in groups:
        shutil.copytree(
            assets / group, destination / group, dirs_exist_ok=True,
            copy_function=copy_changed, ignore=shutil.ignore_patterns(".DS_Store"),
        )
    (destination / XIAOLAI).mkdir(parents=True, exist_ok=True)
    copy_changed(font, destination / XIAOLAI / FONT)
    copy_changed(assets / XIAOLAI / "OFL.txt", destination / XIAOLAI / "OFL.txt")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    stage_assets(ROOT / "assets", args.destination.resolve(), imported=True)

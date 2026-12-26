"""Extract a natural basic-blocks subset from Patrix (32x or 64x) into assets/packs/patrix{,64}/."""

import argparse
from io import BytesIO
import json
from pathlib import Path
import struct
import urllib.request
import zipfile
import zlib

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
MODRINTH_API = "https://api.modrinth.com/v2/project/patrix-32x/version"
USER_AGENT = "survivalcraft-bevy-pack-tool/0.1"
TILE = 32
GRID = 16
VANILLA_BLOCKS = ROOT / "assets/imported/Textures/Blocks.png"

# Temperate lush grass sRGB tint matching Survivalcraft GrassBlock (t=10, h=10, y=65) scaled for 147/255 base.
GRASS_SIDE_TINT = np.array([108.0, 178.0, 72.0], dtype=np.float32) / 255.0
POPLAR_WARM = np.array([1.06, 0.96, 0.78], dtype=np.float32)
MARBLE_WARM = np.array([1.0, 0.96, 0.89], dtype=np.float32)
AUTUMN_A = np.array([150.0, 112.0, 58.0], dtype=np.float32) / 255.0
AUTUMN_B = np.array([122.0, 92.0, 50.0], dtype=np.float32) / 255.0


def mod_toml(res: int) -> str:
    if res == 64:
        pack_id, name = "patrix64", "Patrix 64x"
    else:
        pack_id, name = "patrix", "Patrix 32x"
    return (
        f'id = "{pack_id}"\n'
        f'name = "{name}"\n'
        'version = "0.1.0"\n'
        'kind = "client_only"\n'
        "min_api = 2\n"
    )


class RemoteZip:
    """Read individual entries from a remote zip via HTTP Range requests."""

    def __init__(self, url: str):
        self.url = url
        head = urllib.request.Request(url, method="HEAD", headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(head, timeout=20) as resp:
            self.size = int(resp.headers["Content-Length"])
        eocd_buf = self._range(max(0, self.size - 65536), self.size - 1)
        eocd = eocd_buf.rfind(b"PK\x05\x06")
        if eocd < 0:
            raise RuntimeError("Zip EOCD not found")
        _, _, _, _, total, cd_size, cd_offset, _ = struct.unpack(
            "<4sHHHHIIH", eocd_buf[eocd : eocd + 22]
        )
        cd = self._range(cd_offset, cd_offset + cd_size - 1)
        self.index = {}
        pos = 0
        for _ in range(total):
            if pos + 46 > len(cd) or cd[pos : pos + 4] != b"PK\x01\x02":
                break
            method = struct.unpack("<H", cd[pos + 10 : pos + 12])[0]
            csize, _ = struct.unpack("<II", cd[pos + 20 : pos + 28])
            fn_len, ex_len, cm_len = struct.unpack("<HHH", cd[pos + 28 : pos + 34])
            lhoff = struct.unpack("<I", cd[pos + 42 : pos + 46])[0]
            name = cd[pos + 46 : pos + 46 + fn_len].decode("utf-8", "replace")
            self.index[name] = (method, csize, lhoff)
            pos += 46 + fn_len + ex_len + cm_len

    def _range(self, start: int, end: int) -> bytes:
        req = urllib.request.Request(
            self.url,
            headers={"User-Agent": USER_AGENT, "Range": f"bytes={start}-{end}"},
        )
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.read()

    def has(self, name: str) -> bool:
        return name in self.index

    def read(self, name: str) -> bytes:
        method, csize, lhoff = self.index[name]
        header = self._range(lhoff, lhoff + 29)
        fn_len, ex_len = struct.unpack("<HH", header[26:30])
        data_start = lhoff + 30 + fn_len + ex_len
        raw = self._range(data_start, data_start + csize - 1) if csize > 0 else b""
        if method == 8:
            return zlib.decompress(raw, -15)
        if method == 0:
            return raw
        raise RuntimeError(f"Unsupported zip method {method} for {name}")


class LocalZip:
    def __init__(self, path: Path):
        self._zf = zipfile.ZipFile(path, "r")
        self._names = set(self._zf.namelist())

    def has(self, name: str) -> bool:
        return name in self._names

    def read(self, name: str) -> bytes:
        return self._zf.read(name)

    def close(self):
        self._zf.close()


class DirArchive:
    """Read entries from an unpacked Patrix directory (addon/ overrides basic/)."""

    def __init__(self, root: Path):
        self._roots = [p for p in (root / "addon", root / "basic", root) if p.is_dir()]

    def _resolve(self, name: str) -> Path | None:
        for base in self._roots:
            candidate = base / name
            if candidate.is_file():
                return candidate
        return None

    def has(self, name: str) -> bool:
        return self._resolve(name) is not None

    def read(self, name: str) -> bytes:
        path = self._resolve(name)
        if path is None:
            raise FileNotFoundError(f"Entry not found in {self._roots}: {name}")
        return path.read_bytes()


def latest_patrix_url() -> str:
    req = urllib.request.Request(MODRINTH_API, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=20) as resp:
        versions = json.loads(resp.read().decode("utf-8"))
    for ver in versions:
        for f in ver.get("files", []):
            if f["filename"].endswith("_32x_basic.zip"):
                print(f"Using Modrinth {ver['version_number']}: {f['filename']}")
                return f["url"]
    raise RuntimeError("No Patrix 32x basic zip found on Modrinth")


def resolve_path(name: str) -> str:
    return name if name.startswith("assets/") else f"assets/minecraft/textures/block/{name}.png"


def first_existing(archive, candidates: tuple[str, ...]) -> str | None:
    for c in candidates:
        if archive.has(resolve_path(c)):
            return c
    return None


def load_rgba(archive, name: str) -> np.ndarray:
    img = Image.open(BytesIO(archive.read(resolve_path(name)))).convert("RGBA")
    if img.size != (TILE, TILE):
        img = img.resize((TILE, TILE), Image.Resampling.LANCZOS)
    return np.asarray(img, dtype=np.float32) / 255.0


def load_with_ao(archive, name: str, strength: float = 0.15) -> np.ndarray:
    rgba = load_rgba(archive, name)
    p = resolve_path(name)
    n_path = p.removesuffix(".png") + "_n.png"
    if archive.has(n_path):
        norm = Image.open(BytesIO(archive.read(n_path))).convert("RGBA")
        if norm.size != (TILE, TILE):
            norm = norm.resize((TILE, TILE), Image.Resampling.LANCZOS)
        n_arr = np.asarray(norm, dtype=np.float32) / 255.0
        ao = (1.0 - strength) + strength * n_arr[:, :, 2]
        rgba[:, :, :3] = np.clip(rgba[:, :, :3] * ao[:, :, None], 0.0, 1.0)
    return rgba


def luminance(rgb: np.ndarray) -> np.ndarray:
    return 0.2126 * rgb[:, :, 0] + 0.7152 * rgb[:, :, 1] + 0.0722 * rgb[:, :, 2]


def to_grayscale(rgba: np.ndarray, target_mean: float) -> np.ndarray:
    out = rgba.copy()
    gray = luminance(out[:, :, :3])
    mask = out[:, :, 3] > 0.05
    if np.any(mask):
        mean = float(gray[mask].mean())
        if mean > 1e-4:
            gray = gray * ((target_mean / 255.0) / mean)
    gray = np.clip(gray, 0.0, 1.0)
    out[:, :, 0] = gray
    out[:, :, 1] = gray
    out[:, :, 2] = gray
    return out


def to_neutral_tintable(rgba: np.ndarray, target_mean: float, keep_chroma: float = 0.35) -> np.ndarray:
    """Cancel average Patrix tint-compensation bias while keeping subtle blade/leaf micro-hue variation."""
    out = rgba.copy()
    gray = luminance(out[:, :, :3])
    mask = out[:, :, 3] > 0.05
    if np.any(mask):
        g_mean = float(gray[mask].mean())
        if g_mean > 1e-4:
            norm_gray = gray * ((target_mean / 255.0) / g_mean)
        else:
            norm_gray = gray
        if keep_chroma > 0.0:
            chroma = out[:, :, :3] / np.maximum(gray[:, :, None], 1e-3)
            c_mean = chroma[mask].mean(axis=0)
            c_norm = np.clip(chroma / np.maximum(c_mean[None, None, :], 1e-3), 0.4, 1.8)
            tint = 1.0 + keep_chroma * (c_norm - 1.0)
            out[:, :, :3] = np.clip(norm_gray[:, :, None] * tint, 0.0, 1.0)
        else:
            out[:, :, :3] = np.clip(norm_gray[:, :, None], 0.0, 1.0)
    return out


def alpha_over(bg: np.ndarray, fg: np.ndarray) -> np.ndarray:
    out = np.zeros_like(bg)
    fa = fg[:, :, 3:4]
    ba = bg[:, :, 3:4]
    oa = fa + ba * (1.0 - fa)
    num = fg[:, :, :3] * fa + bg[:, :, :3] * ba * (1.0 - fa)
    out[:, :, :3] = np.where(oa > 1e-5, num / np.maximum(oa, 1e-5), 0.0)
    out[:, :, 3:4] = oa
    return np.clip(out, 0.0, 1.0)


def scale_mean_rgb(rgba: np.ndarray, target_mean: float) -> np.ndarray:
    out = rgba.copy()
    mask = out[:, :, 3] > 0.05
    if np.any(mask):
        mean = float(luminance(out[:, :, :3])[mask].mean())
        if mean > 1e-4:
            out[:, :, :3] = np.clip(out[:, :, :3] * ((target_mean / 255.0) / mean), 0.0, 1.0)
    return out


def thicken_leaf(rgba: np.ndarray, target_mean: float, bg_scale: float = 0.72, bg_alpha: float = 0.45) -> np.ndarray:
    # Patrix leaves assume bushy multi-quad MC models; layer a light darkened copy underneath without choking gaps.
    back = np.roll(rgba, shift=(TILE // 2, TILE // 2), axis=(0, 1)).copy()
    back[:, :, :3] *= bg_scale
    back[:, :, 3] *= bg_alpha
    layered = alpha_over(back, rgba)
    return to_neutral_tintable(layered, target_mean, keep_chroma=0.35)


def build_grass_side(archive, dirt: np.ndarray) -> np.ndarray:
    base = dirt.copy()
    side_path = first_existing(
        archive,
        (
            "assets/minecraft/optifine/ctm/patrix/grass/block/side_default/1.png",
            "grass_block_side",
        ),
    )
    if side_path is not None:
        side = load_with_ao(archive, side_path, strength=0.18)
        # Blend top dirt rows with Patrix rooted side texture while keeping the lower edge identical to slot 2.
        t = np.linspace(1.0, 0.0, TILE, dtype=np.float32)[:, None, None]
        w = np.clip((t - 0.35) / 0.45, 0.0, 1.0)
        base[:, :, :3] = base[:, :, :3] * (1.0 - w) + side[:, :, :3] * w
    ovl_path = first_existing(
        archive,
        (
            "assets/minecraft/optifine/ctm/patrix/grass/block/side_overlay/1.png",
            "grass_block_side_overlay",
        ),
    )
    overlay = load_with_ao(archive, ovl_path or "grass_block_side_overlay")
    gray = luminance(overlay[:, :, :3])
    mask = overlay[:, :, 3] > 0.05
    if np.any(mask):
        mean = float(gray[mask].mean())
        if mean > 1e-4:
            gray = np.clip(gray * (0.95 / mean), 0.0, 1.25)
    tinted = overlay.copy()
    for c in range(3):
        tinted[:, :, c] = np.clip(gray * GRASS_SIDE_TINT[c], 0.0, 1.0)
    out = alpha_over(base, tinted)
    out[:, :, 3] = 1.0
    return out


def build_fallen_leaves(archive) -> np.ndarray:
    oak = load_rgba(archive, "oak_leaves")
    birch = load_rgba(archive, "birch_leaves")
    oak_g = to_grayscale(oak, 185.0)
    birch_g = to_grayscale(birch, 195.0)
    scale = TILE // 32
    under = np.roll(birch_g, shift=(12 * scale, 18 * scale), axis=(0, 1)).copy()
    mid = np.roll(oak_g, shift=(22 * scale, 8 * scale), axis=(0, 1)).copy()
    for c in range(3):
        under[:, :, c] = np.clip(under[:, :, c] * AUTUMN_B[c] * 1.25, 0.0, 1.0)
        mid[:, :, c] = np.clip(mid[:, :, c] * AUTUMN_A[c] * 1.25, 0.0, 1.0)
        oak_g[:, :, c] = np.clip(oak_g[:, :, c] * AUTUMN_A[c] * 1.38, 0.0, 1.0)
    return alpha_over(alpha_over(under, mid), oak_g)


def paste_slot(atlas: np.ndarray, slot: int, tile: np.ndarray):
    x = (slot % GRID) * TILE
    y = (slot // GRID) * TILE
    atlas[y : y + TILE, x : x + TILE] = np.clip(np.round(tile * 255.0), 0, 255).astype(np.uint8)


def main():
    global TILE
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--res", type=int, choices=(32, 64), default=32, help="Atlas tile resolution")
    parser.add_argument("--zip", type=Path, help="Optional local Patrix basic zip")
    parser.add_argument("--src-dir", type=Path, help="Optional unpacked Patrix directory (addon/ + basic/)")
    args = parser.parse_args()

    TILE = args.res
    pack_dir = ROOT / ("assets/packs/patrix64" if TILE == 64 else "assets/packs/patrix")

    if not VANILLA_BLOCKS.is_file():
        raise FileNotFoundError(f"Missing vanilla atlas: {VANILLA_BLOCKS}")
    base_img = Image.open(VANILLA_BLOCKS).convert("RGBA")
    if base_img.size != (GRID * TILE, GRID * TILE):
        base_img = base_img.resize((GRID * TILE, GRID * TILE), Image.Resampling.NEAREST)
    atlas = np.asarray(base_img, dtype=np.uint8).copy()

    if args.src_dir:
        archive = DirArchive(args.src_dir)
    elif args.zip:
        archive = LocalZip(args.zip)
    elif TILE == 64:
        raise SystemExit("--res 64 requires --src-dir or --zip (Modrinth auto-download only provides 32x)")
    else:
        archive = RemoteZip(latest_patrix_url())

    try:
        dirt_path = first_existing(
            archive,
            ("assets/minecraft/optifine/ctm/patrix/dirt/default/1.png", "dirt"),
        )
        dirt = load_with_ao(archive, dirt_path or "dirt", strength=0.18)

        planks_path = first_existing(
            archive,
            ("assets/minecraft/optifine/ctm/patrix/planks/oak/1.png", "oak_planks"),
        )
        planks = load_with_ao(archive, planks_path or "oak_planks")

        poplar_log_path = first_existing(
            archive,
            (
                "pale_oak_log",
                "assets/minecraft/optifine/ctm/patrix/log/acacia/1.png",
                "acacia_log",
                "birch_log",
            ),
        )
        poplar_log = load_with_ao(archive, poplar_log_path or "birch_log")
        poplar_log[:, :, :3] = np.clip(poplar_log[:, :, :3] * POPLAR_WARM[None, None, :], 0.0, 1.0)

        grass_top_path = first_existing(
            archive,
            (
                "assets/minecraft/textures/block/extra/grass_block_top_extra.png",
                "assets/minecraft/optifine/ctm/patrix/grass/block/top/1.png",
                "grass_block_top",
            ),
        )
        short_grass_path = first_existing(
            archive,
            ("short_grass", "assets/minecraft/optifine/ctm/patrix/grass/plant/short/4.png"),
        )
        short_grass_raw = load_rgba(archive, short_grass_path or "short_grass")
        if archive.has(resolve_path("tall_grass_bottom")) and archive.has(resolve_path("tall_grass_top")):
            bottom = load_rgba(archive, "tall_grass_bottom")
            top = load_rgba(archive, "tall_grass_top")
            stacked = np.concatenate([top, bottom], axis=0)
            tall_grass_85 = (
                np.asarray(
                    Image.fromarray(np.clip(np.round(stacked * 255.0), 0, 255).astype(np.uint8), "RGBA").resize(
                        (TILE, TILE), Image.Resampling.LANCZOS
                    ),
                    dtype=np.float32,
                )
                / 255.0
            )
        elif archive.has(resolve_path("tall_grass_bottom")):
            tall_grass_85 = load_rgba(archive, "tall_grass_bottom")
        else:
            tg_path = first_existing(archive, ("bush", "tall_grass_top"))
            tall_grass_85 = load_rgba(archive, tg_path or "tall_grass_top")

        poplar_sapling = first_existing(archive, ("poplar_sapling", "pale_oak_sapling", "oak_sapling"))
        dry_grass_path = first_existing(archive, ("short_dry_grass", "fern", "dead_bush"))

        slots = {
            # Dirt & Soil
            2: dirt,
            37: load_with_ao(archive, "farmland"),
            53: load_with_ao(archive, "farmland_moist"),
            # Grass & Ground Plants
            0: to_neutral_tintable(load_with_ao(archive, grass_top_path or "grass_block_top"), 147.0, keep_chroma=0.32),
            3: build_grass_side(archive, dirt),
            84: to_neutral_tintable(short_grass_raw, 128.0, keep_chroma=0.40),
            85: to_neutral_tintable(tall_grass_85, 128.0, keep_chroma=0.40),
            10: to_grayscale(load_rgba(archive, "vine"), 105.0),
            12: load_rgba(archive, "poppy"),
            13: load_rgba(archive, "allium"),
            14: load_rgba(archive, "oxeye_daisy"),
            55: load_rgba(archive, dry_grass_path or "dead_bush"),
            71: load_rgba(archive, "dead_bush"),
            # Wood, Planks, Leaves, Saplings, Fallen Leaves
            20: load_with_ao(
                archive,
                first_existing(
                    archive,
                    ("assets/minecraft/optifine/ctm/patrix/log/oak/1.png", "oak_log"),
                )
                or "oak_log",
            ),
            117: load_with_ao(
                archive,
                first_existing(
                    archive,
                    ("assets/minecraft/optifine/ctm/patrix/log/birch/1.png", "birch_log"),
                )
                or "birch_log",
            ),
            116: load_with_ao(
                archive,
                first_existing(
                    archive,
                    ("assets/minecraft/optifine/ctm/patrix/log/spruce/1.png", "spruce_log"),
                )
                or "spruce_log",
            ),
            109: poplar_log,
            21: load_with_ao(archive, "oak_log_top"),
            4: planks,
            23: to_grayscale(planks, 225.0),
            52: thicken_leaf(load_rgba(archive, "oak_leaves"), 137.0),
            107: thicken_leaf(load_rgba(archive, "birch_leaves"), 148.0),
            132: thicken_leaf(load_rgba(archive, "spruce_leaves"), 114.0),
            108: build_fallen_leaves(archive),
            56: load_rgba(archive, "oak_sapling"),
            72: load_rgba(archive, "birch_sapling"),
            73: load_rgba(archive, "spruce_sapling"),
            110: load_rgba(archive, poplar_sapling or "oak_sapling"),
        }

        # Outer 3D leaf sprigs in verified-unused transparent vanilla slots (123, 139, 155).
        for slot, rel, mean in (
            (123, "assets/minecraft/textures/block/extra/oak_leaves_extra.png", 142.0),
            (139, "assets/minecraft/textures/block/extra/birch_leaves_extra.png", 152.0),
            (155, "assets/minecraft/textures/block/extra/spruce_leaves_extra.png", 120.0),
        ):
            if archive.has(rel):
                slots[slot] = to_neutral_tintable(load_rgba(archive, rel), mean, keep_chroma=0.35)

        # Stone, Sand, Gravel, Ores, Bricks, Snow & Ice (CTM-only where base PNGs may carry watermarks).
        optional_blocks = [
            (1, ("assets/minecraft/optifine/ctm/patrix/stone/1.png",), lambda a, p: to_grayscale(load_with_ao(a, p, 0.18), 129.0)),
            (6, ("assets/minecraft/optifine/ctm/patrix/basalt/natural/1.png",), lambda a, p: load_with_ao(a, p, 0.18)),
            (7, ("assets/minecraft/optifine/ctm/patrix/calcite/1.png",), lambda a, p: np.clip(load_with_ao(a, p, 0.15) * np.append(MARBLE_WARM, 1.0)[None, None, :], 0.0, 1.0)),
            (16, ("assets/minecraft/optifine/ctm/patrix/cobblestone/default/1.png",), lambda a, p: load_with_ao(a, p, 0.2)),
            (17, ("assets/minecraft/optifine/ctm/patrix/bedrock/1.png",), lambda a, p: load_with_ao(a, p, 0.2)),
            (18, ("assets/minecraft/optifine/ctm/patrix/sand/yellow/1.png",), lambda a, p: load_with_ao(a, p, 0.12)),
            (176, ("sandstone",), lambda a, p: load_with_ao(a, p, 0.15)),
            (19, ("assets/minecraft/optifine/ctm/patrix/gravel/1.png",), lambda a, p: load_with_ao(a, p, 0.18)),
            (32, ("assets/minecraft/optifine/ctm/patrix/ore/copper/1.png",), lambda a, p: load_with_ao(a, p, 0.18)),
            (33, ("assets/minecraft/optifine/ctm/patrix/ore/iron/1.png",), lambda a, p: load_with_ao(a, p, 0.18)),
            (34, ("assets/minecraft/optifine/ctm/patrix/ore/coal/1.png",), lambda a, p: load_with_ao(a, p, 0.18)),
            (54, ("assets/minecraft/optifine/ctm/patrix/stone_bricks/default/1.png",), lambda a, p: load_with_ao(a, p, 0.18)),
            (70, ("assets/minecraft/optifine/ctm/patrix/bricks/1.png",), lambda a, p: load_with_ao(a, p, 0.18)),
            (65, ("assets/minecraft/optifine/ctm/patrix/ice/default/1.png",), lambda a, p: scale_mean_rgb(load_rgba(a, p), 215.0)),
            (66, ("assets/minecraft/optifine/ctm/patrix/snow/1.png",), lambda a, p: load_rgba(a, p)),
        ]
        for slot, candidates, builder in optional_blocks:
            chosen = first_existing(archive, candidates)
            if chosen is not None:
                tile = builder(archive, chosen)
                tile[:, :, 3] = 1.0
                slots[slot] = tile

        snow_path = first_existing(
            archive,
            (
                "assets/minecraft/optifine/ctm/patrix/grass/block/side_snow/1.png",
                "grass_block_snow",
            ),
        )
        if snow_path is not None:
            snow_side = load_with_ao(archive, snow_path)
            t = np.linspace(1.0, 0.0, TILE, dtype=np.float32)[:, None, None]
            w = np.clip((t - 0.35) / 0.45, 0.0, 1.0)
            snow_blended = dirt.copy()
            snow_blended[:, :, :3] = snow_blended[:, :, :3] * (1.0 - w) + snow_side[:, :, :3] * w
            snow_blended[:, :, 3] = 1.0
            slots[68] = snow_blended

        for slot, tile in sorted(slots.items()):
            paste_slot(atlas, slot, tile)
            mask = tile[:, :, 3] > 0.35
            rgb = tile[:, :, :3][mask] * 255.0
            mean = rgb.mean(axis=0) if len(rgb) else np.zeros(3)
            print(
                f"slot {slot:3d}: mean=({mean[0]:5.1f},{mean[1]:5.1f},{mean[2]:5.1f}) "
                f"cov>0.35={100.0 * mask.mean():5.1f}%"
            )
    finally:
        if isinstance(archive, LocalZip):
            archive.close()

    out_png = pack_dir / "assets/Textures/Blocks.png"
    out_png.parent.mkdir(parents=True, exist_ok=True)
    Image.fromarray(atlas, mode="RGBA").save(out_png)
    (pack_dir / "mod.toml").write_text(mod_toml(TILE), encoding="utf-8", newline="\n")
    print(f"Wrote {out_png} ({out_png.stat().st_size} bytes, {GRID * TILE}x{GRID * TILE})")


if __name__ == "__main__":
    main()

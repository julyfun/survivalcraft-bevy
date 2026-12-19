"""Bake a single packed Bestiary thumbnail sprite sheet from creature GLBs.

Traverses each GLB's rigid scene-graph node hierarchy (multiplying ancestor
matrices), overrides embedded textures with each creature's external PNG, and
rasterizes a transparent 3/4 view with a numpy z-buffer into a 10x5 atlas
with a 2px inner gutter per tile.
"""
import json
from pathlib import Path

import numpy as np
import trimesh
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
COLS = 10
ROWS = 5
TILE_W = 150
TILE_H = 120
GUTTER = 2
OUT_PATH = ROOT / "assets/baked/bestiary_thumbs.png"


def load_creature_mesh(glb_path: Path, tex_path: Path):
    scene = trimesh.load(str(glb_path), force="scene", process=False)
    tex = Image.open(tex_path).convert("RGBA")
    tex_arr = np.asarray(tex, dtype=np.float32) / 255.0

    tris_list = []
    uvs_list = []
    for node_name in scene.graph.nodes_geometry:
        transform, geom_name = scene.graph[node_name]
        geom = scene.geometry[geom_name]
        if len(geom.faces) == 0:
            continue
        verts = np.asarray(geom.vertices, dtype=np.float32)
        world_v = (verts @ transform[:3, :3].T) + transform[:3, 3]
        faces = np.asarray(geom.faces, dtype=np.int32)
        tris = world_v[faces]  # (F, 3, 3)

        uv = getattr(getattr(geom, "visual", None), "uv", None)
        if uv is not None and len(uv) == len(verts):
            f_uv = np.asarray(uv, dtype=np.float32)[faces]
        else:
            f_uv = np.zeros((len(faces), 3, 2), dtype=np.float32)
        tris_list.append(tris)
        uvs_list.append(f_uv)

    if not tris_list:
        return None, None, tex_arr
    return np.concatenate(tris_list, axis=0), np.concatenate(uvs_list, axis=0), tex_arr


def rot_y(deg: float) -> np.ndarray:
    r = np.deg2rad(deg)
    c, s = np.cos(r), np.sin(r)
    return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]], dtype=np.float32)


def rot_x(deg: float) -> np.ndarray:
    r = np.deg2rad(deg)
    c, s = np.cos(r), np.sin(r)
    return np.array([[1, 0, 0], [0, c, -s], [0, s, c]], dtype=np.float32)


def render_tile(tris: np.ndarray, uvs: np.ndarray, tex: np.ndarray, w: int, h: int) -> np.ndarray:
    # 3/4 view matching SC Bestiary preview orientation.
    rot = rot_x(24.0) @ rot_y(-142.0)
    r_tris = tris @ rot.T

    pts = r_tris.reshape(-1, 3)
    bmin = pts.min(axis=0)
    bmax = pts.max(axis=0)
    center = 0.5 * (bmin + bmax)
    span = np.maximum(bmax - bmin, 1e-4)

    pad_w = w - 2 * GUTTER - 8
    pad_h = h - 2 * GUTTER - 8
    scale = min(pad_w / span[0], pad_h / span[1])

    screen = np.empty_like(r_tris)
    screen[..., 0] = (r_tris[..., 0] - center[0]) * scale + w * 0.5
    screen[..., 1] = -(r_tris[..., 1] - center[1]) * scale + h * 0.5
    screen[..., 2] = r_tris[..., 2] - center[2]

    # Triangle normals in rotated view space (double-sided Lambertian shading).
    e1 = r_tris[:, 1] - r_tris[:, 0]
    e2 = r_tris[:, 2] - r_tris[:, 0]
    nrm = np.cross(e1, e2)
    nlen = np.linalg.norm(nrm, axis=1, keepdims=True)
    nrm = nrm / np.maximum(nlen, 1e-6)
    light_dir = np.array([0.45, 0.72, 0.53], dtype=np.float32)
    light_dir /= np.linalg.norm(light_dir)
    shade = 0.58 + 0.42 * np.abs(nrm @ light_dir)

    out = np.zeros((h, w, 4), dtype=np.float32)
    zbuf = np.full((h, w), -1e9, dtype=np.float32)
    th, tw = tex.shape[:2]

    for i in range(len(screen)):
        p = screen[i]
        uv = uvs[i]
        x0, y0, z0 = p[0]
        x1, y1, z1 = p[1]
        x2, y2, z2 = p[2]

        denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2)
        if abs(denom) < 1e-5:
            continue

        minx = max(GUTTER, int(np.floor(min(x0, x1, x2))))
        maxx = min(w - GUTTER - 1, int(np.ceil(max(x0, x1, x2))))
        miny = max(GUTTER, int(np.floor(min(y0, y1, y2))))
        maxy = min(h - GUTTER - 1, int(np.ceil(max(y0, y1, y2))))
        if minx > maxx or miny > maxy:
            continue

        xs = np.arange(minx, maxx + 1, dtype=np.float32) + 0.5
        ys = np.arange(miny, maxy + 1, dtype=np.float32) + 0.5
        gx, gy = np.meshgrid(xs, ys)

        w0 = ((y1 - y2) * (gx - x2) + (x2 - x1) * (gy - y2)) / denom
        w1 = ((y2 - y0) * (gx - x2) + (x0 - x2) * (gy - y2)) / denom
        w2 = 1.0 - w0 - w1
        inside = (w0 >= -1e-4) & (w1 >= -1e-4) & (w2 >= -1e-4)
        if not np.any(inside):
            continue

        z = w0 * z0 + w1 * z1 + w2 * z2
        sub_z = zbuf[miny:maxy + 1, minx:maxx + 1]
        mask = inside & (z > sub_z)
        if not np.any(mask):
            continue

        u = np.mod(w0 * uv[0, 0] + w1 * uv[1, 0] + w2 * uv[2, 0], 1.0)
        # trimesh flips V on glTF import; convert back to PNG top-down row coordinate.
        v = 1.0 - np.mod(w0 * uv[0, 1] + w1 * uv[1, 1] + w2 * uv[2, 1], 1.0)
        tx = np.clip((u * (tw - 1)).astype(np.int32), 0, tw - 1)
        ty = np.clip((v * (th - 1)).astype(np.int32), 0, th - 1)
        col = tex[ty, tx]
        # Alpha cutout for feather/fin cards.
        alpha_ok = col[..., 3] > 0.25
        draw = mask & alpha_ok
        if not np.any(draw):
            continue

        sub_z[draw] = z[draw]
        sub_out = out[miny:maxy + 1, minx:maxx + 1]
        lit = np.empty_like(col)
        lit[..., :3] = np.clip(col[..., :3] * shade[i], 0.0, 1.0)
        lit[..., 3] = 1.0
        sub_out[draw] = lit[draw]

    return (out * 255.0 + 0.5).astype(np.uint8)


def main():
    bestiary = json.loads((ROOT / "data/bestiary.json").read_text(encoding="utf-8"))
    creatures = bestiary["creatures"]
    if len(creatures) > COLS * ROWS:
        raise SystemExit(f"Atlas {COLS}x{ROWS} cannot fit {len(creatures)} creatures")

    atlas = np.zeros((ROWS * TILE_H, COLS * TILE_W, 4), dtype=np.uint8)
    for idx, c in enumerate(creatures):
        glb = ROOT / "assets/imported" / f"{c['model']}.glb"
        tex = ROOT / "assets/imported" / f"{c['texture']}.png"
        tris, uvs, tex_arr = load_creature_mesh(glb, tex)
        if tris is None:
            raise SystemExit(f"Empty mesh for {c['id']}: {glb}")
        tile = render_tile(tris, uvs, tex_arr, TILE_W, TILE_H)
        col = idx % COLS
        row = idx // COLS
        atlas[row * TILE_H:(row + 1) * TILE_H, col * TILE_W:(col + 1) * TILE_W] = tile

    OUT_PATH.parent.mkdir(parents=True, exist_ok=True)
    Image.fromarray(atlas, mode="RGBA").save(OUT_PATH, format="PNG")
    print(json.dumps({
        "atlas": str(OUT_PATH.relative_to(ROOT)),
        "size": [COLS * TILE_W, ROWS * TILE_H],
        "creatures": len(creatures),
        "bytes": OUT_PATH.stat().st_size,
    }))


if __name__ == "__main__":
    main()

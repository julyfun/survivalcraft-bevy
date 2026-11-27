"""Ray-test original sky geometry and textures against actual Bevy GPU captures."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
data = json.loads((ROOT / 'validation/sky-native-report.json').read_text())
source = json.loads((ROOT / 'tests/fixtures/sky24/reference.json').read_bytes())
texture_cache = {}


def linear(rgb):
    return np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)


def srgb(rgb):
    rgb = np.clip(rgb, 0, 1)
    return np.where(rgb <= .0031308, rgb * 12.92, 1.055 * rgb ** (1 / 2.4) - .055)


def texture(name, uv):
    if name not in texture_cache:
        pixels = np.asarray(Image.open(ROOT / f'assets/imported/Textures/{name}.png').convert('RGBA'), dtype=np.float64) / 255
        pixels[..., :3] = linear(pixels[..., :3])
        texture_cache[name] = pixels
    image = texture_cache[name]
    height, width = image.shape[:2]
    p = uv * [width, height] - .5
    lo = np.floor(p).astype(int)
    fraction = p - lo
    out = np.zeros((len(uv), 4))
    for dx, dy in [(0, 0), (1, 0), (0, 1), (1, 1)]:
        ix, iy = lo[:, 0] + dx, lo[:, 1] + dy
        if name == 'Clouds':
            ix, iy = ix % width, iy % height
        else:
            ix, iy = np.clip(ix, 0, width-1), np.clip(iy, 0, height-1)
        weight = (fraction[:, 0] if dx else 1-fraction[:, 0]) * (fraction[:, 1] if dy else 1-fraction[:, 1])
        out += image[iy, ix] * weight[:, None]
    return out


# Screen rays include a coarse sky grid and a denser central celestial region.
grid = [(x, y) for y in range(55, 700, 65) for x in range(55, 1140, 80)]
grid += [(590+x, 360+y) for y in range(-70, 71, 7) for x in range(-70, 71, 7)]
pixels = np.array(sorted(set(grid)))
reports = {}
for case in data['cases']:
    index = case['source_case']
    f = source['samples'][index]
    image = np.asarray(Image.open(ROOT / f'validation/sky-native-source-{index}.png').convert('RGBA'), dtype=np.int16)
    assert image.shape == (720, 1180, 4)
    eye = np.array(f['input']['eye'])
    forward = np.array(f['input']['direction'])
    forward /= np.linalg.norm(forward)
    right = np.cross(forward, [0, 1, 0])
    right /= np.linalg.norm(right)
    up = np.cross(right, forward)
    tangent = math.tan(math.radians(data['fov_degrees']) / 2)
    nx = (2*(pixels[:, 0]+.5)/1180-1) * (1180/720) * tangent
    ny = (1-2*(pixels[:, 1]+.5)/720) * tangent
    rays = forward + nx[:, None]*right + ny[:, None]*up
    result = np.broadcast_to(linear(np.array([23, 31, 47])/255), (len(rays), 3)).copy()
    safe = np.ones(len(rays), dtype=bool)
    hit_counts = {}
    batches = [dict(texture=None, vertices=f['vertices'], indices=source['indices'], layer=-1)]
    batches += sorted(f['batches'], key=lambda b: b['layer'])
    for batch in batches:
        name = batch['texture']
        vertices = batch['vertices']
        positions = np.array([v['p'] for v in vertices], dtype=np.float64)
        if name is None:
            positions += eye
        colors = np.array([v['color'] for v in vertices], dtype=np.float64)/255
        colors[:, :3] = linear(colors[:, :3])
        uv = np.array([v.get('uv', [0, 0]) for v in vertices], dtype=np.float64)
        hit_counts[name or 'dome'] = 0
        for a, b, c in np.array(batch['indices']).reshape(-1, 3):
            edge1, edge2 = positions[b]-positions[a], positions[c]-positions[a]
            h = np.cross(rays, edge2)
            determinant = h @ edge1
            valid = abs(determinant) > 1e-9
            reciprocal = np.divide(1., determinant, out=np.zeros_like(determinant), where=valid)
            s = eye-positions[a]
            u = (h @ s)*reciprocal
            q = np.cross(s, edge1)
            v = (rays @ q)*reciprocal
            distance = np.dot(edge2, q)*reciprocal
            hit = valid & (u >= 0) & (v >= 0) & (u+v <= 1) & (distance >= .1) & (distance <= 2400)
            near_edge = np.minimum(np.minimum(abs(u), abs(v)), abs(1-u-v)) < 1e-5
            safe &= ~(hit & near_edge)
            if not hit.any():
                continue
            weights = np.stack([1-u[hit]-v[hit], u[hit], v[hit]], axis=1)
            color = weights @ colors[[a, b, c]]
            if name is None:
                fog = linear(np.array(f['fog_color'][:3])/255)
                result[hit] = color[:, :3]*(1-f['sky_fog']) + fog*f['sky_fog']
            else:
                color *= texture(name, weights @ uv[[a, b, c]])
                if name == 'SkyGlow':
                    result[hit] += color[:, :3]*color[:, 3, None]
                else:
                    result[hit] = color[:, :3] + result[hit]*(1-color[:, 3, None])
            hit_counts[name or 'dome'] += int(hit.sum())
    expected = np.rint(srgb(result)*255).astype(np.int16)
    actual = image[pixels[:, 1], pixels[:, 0], :3]
    errors = abs(actual-expected).max(axis=1)
    reports[str(index)] = {'checked_pixels': int(safe.sum()), 'excluded_triangle_edge_pixels': int((~safe).sum()),
                           'max_rgb_error': int(errors[safe].max()), 'pixels_over_three': int((errors[safe] > 3).sum()),
                           'opaque': bool((image[..., 3] == 255).all()), 'intersections': hit_counts}
result = {'cases': reports, 'checked_pixels': sum(c['checked_pixels'] for c in reports.values()),
          'scope': 'Independent ray/triangle interpolation of original captured geometry, original texture bilinear sampling, source sky-layer ordering and blend/depth-read contract on the Bevy linear-color path. Excludes near-edge rasterization ambiguity; no original device pixel claim.'}
(ROOT / 'validation/sky-native-checks.json').write_text(json.dumps(result, indent=2)+'\n')
print(json.dumps(result, indent=2))
assert data['native_gpu_capture'] and data['source_geometry_injection']
assert len(reports) == 12 and result['checked_pixels'] > 5000
assert all(c['pixels_over_three'] == 0 and c['opaque'] for c in reports.values())

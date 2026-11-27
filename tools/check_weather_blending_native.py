"""Check actual GPU premultiplied blend, depth-write/read and texture-cutout contracts."""
import json
from pathlib import Path

import numpy as np
from PIL import Image

root = Path(__file__).resolve().parent.parent
meta = json.loads((root/'validation/weather-blending-native.json').read_bytes())
image = np.array(Image.open(root/'validation/weather-blending-native.png').convert('RGBA'))
texture = np.array(Image.open(root/'assets/imported/Textures/RainSplashParticle.png').convert('RGBA'))


def linear(rgb):
    x = np.asarray(rgb, dtype=float)/255
    return np.where(x <= .04045, x/12.92, ((x+.055)/1.055)**2.4)


def srgb(rgb):
    x = np.asarray(rgb, dtype=float)
    return np.rint(np.clip(np.where(x <= .0031308, 12.92*x, 1.055*x**(1/2.4)-.055), 0, 1)*255).astype(int)


bg = linear(meta['background'])
foreground = srgb(linear(meta['front'][:3])+(1-meta['front'][3]/255)*bg)
green = np.array(meta['behind'][:3])
errors = {}
for i, ((cx, cy), name) in enumerate(zip(meta['centers'], meta['cases'])):
    actual = image[cy-39:cy+39,cx-39:cx+39,:3].astype(int)
    if i in (0, 1):
        expected = np.broadcast_to(foreground, actual.shape)
    elif i in (2, 3):
        expected = np.broadcast_to(green, actual.shape)
    else:
        yy, xx = np.mgrid[1:79,1:79]
        tx = np.floor((xx+.5)/80*texture.shape[1]).astype(int)
        ty = np.floor((yy+.5)/80*texture.shape[0]).astype(int)
        texels = texture[ty,tx]
        alpha = texels[...,3:]/255
        blended = srgb(linear(texels[...,:3])+(1-alpha)*bg)
        opaque_back_texel = texture[0,3]
        behind = srgb(linear(opaque_back_texel[:3])*linear(green))
        expected = np.where(alpha>0, blended, behind)
    errors[name] = int(abs(actual-expected).max())
checks = dict(native_gpu_capture=meta['native_gpu_capture'], all_regions_within_one_rgb=all(v<=1 for v in errors.values()), opaque_output=bool((image[...,3]==255).all()), premultiplied_and_depth_write_match=errors['shaft_premultiplied']<=1 and errors['splash_depth_write']<=1, depth_read_keeps_behind_primitive=errors['shaft_depth_read']<=1, transparent_front_does_not_write_depth=errors['splash_zero_alpha_discard']<=1, original_texture_transparent_holes_reveal_behind=errors['splash_texture_cutout']<=1)
report = dict(checks=checks, max_rgb_errors=errors, checked_pixels=5*78*78,
              scope='Actual source-contract material factories, one combined mesh with near-before-far primitives, original texture and independent linear blend calculations. Bevy GPU validation, not original device pixels.')
(root/'validation/weather-blending-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2))
assert all(checks.values())

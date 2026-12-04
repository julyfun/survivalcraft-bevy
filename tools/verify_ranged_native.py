"""Native ordinary-input course. No save/replica mutation after Runtime starts."""
from protocol_version import SAVE_VERSION
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from PIL import Image, ImageStat

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser()
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--mode', choices=['Survival', 'Creative'], default='Survival')
p.add_argument('--locale', choices=['en-US', 'zh-CN'], default='en-US')
p.add_argument('--dpi', type=int, choices=[1, 2], default=1)
p.add_argument('--verify-existing', action='store_true')
a = p.parse_args()
binary = a.binary.resolve()
directory = a.save_dir.resolve()
assert directory.is_relative_to(ROOT / 'target')
assert directory.is_dir() if a.verify_existing else not directory.exists()
directory.parent.mkdir(parents=True, exist_ok=True)
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup', 'which', 'rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent / 'deps'), str(rustc.parent), env.get('PATH', '')])
env.setdefault('WGPU_BACKEND', 'dx12')
stem = f'ranged-native-{a.mode}-{a.locale}-dpi{a.dpi}'
path = ROOT / 'validation' / f'{stem}.json'
old = path.read_bytes() if path.exists() else None
log_path = directory.parent / f'{directory.name}.log'
if not a.verify_existing:
    with log_path.open('w', encoding='utf8') as log:
        subprocess.run([str(binary), '--capture-ranged-ui', '--mode', a.mode,
                        '--locale', a.locale, '--capture-ranged-dpi', str(a.dpi),
                        '--save-dir', str(directory)], cwd=ROOT, env=env,
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=195,
                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    assert path.read_bytes() != old
log = log_path.read_text(encoding='utf8', errors='replace')
assert 'Entity despawned:' not in log and 'panicked at' not in log
r = json.loads(path.read_bytes())
states = r['states']
assert len(states) == 20 and [s['stage'] for s in states] == list(range(20))
assert r['normal_keyboard_mouse_adapter'] and not r['physical_input_claimed']
assert not r['post_runtime_core_inventory_or_camera_writes']
assert r['ordered_save_snapshot_barriers'] == 20
assert all(s['tick'] > s['snapshot_after_save'] and s['render']['ready'] for s in states)
data = lambda stage, slot: states[stage]['inventory']['slots'][slot]['value'] >> 14
attacks = lambda stage: (states[stage]['statistics'] or {}).get('attacks', 0)
assert attacks(0) == 0 and attacks(1) == 0
assert data(1, 0) & 15 == 15 and data(1, 0) & 240 == 16
assert attacks(2) == 1 and data(2, 0) & 255 == 0
assert data(4, 0) & 255 == 16
assert attacks(8) == 2 and data(8, 1) & 255 == 0
assert data(10, 2) & 4 and data(13, 3) & 4
assert attacks(11) == 3 and data(11, 2) & 7 == 0
assert attacks(14) == 11 and data(14, 3) & 7 == 0
assert data(16, 0) & 15 in range(6, 15), 'Capture did not observe a partial draw'
assert data(17, 0) & 255 == 16 and attacks(17) == attacks(19) == 11
assert states[11]['smoke_emissions'] >= 1 and states[14]['smoke_emissions'] >= 2
assert max(states[i]['smoke_active'] for i in [11, 14]) > 0
assert states[19]['smoke_drawn_frames'] > 0
assert states[19]['audio_sinks_observed'] > 0 and states[19]['audio_played'] > 0
for i in [1, 7, 10, 13, 16]:
    assert states[i]['aim'] and states[i]['sights_visible'] and min(states[i]['sights_size']) > 30
    expected = states[i]['sights_projected_physical']
    assert max(abs(x-y) for x,y in zip(states[i]['sights_center'], expected['center'])) < 4
    assert max(abs(x-expected['size']) for x in states[i]['sights_size']) < 4
for i in [2, 3, 4, 8, 11, 14, 17, 19]:
    assert states[i]['aim'] is None and not states[i]['sights_visible']
final = states[19]['inventory']['slots']
for slot, wear in [(0, 39), (1, 20), (2, 24), (3, 24)]:
    initial = [37, 19, 23, 23][slot]
    assert (final[slot]['value'] >> 22) & 255 == (wear if a.mode == 'Survival' else initial)
assert final[10]['count'] == (4 if a.mode == 'Survival' else 9999)
save = json.loads(next(directory.glob('*.server.json')).read_bytes())
owner = save['players'][str(save['local_owner'])]
assert save['version'] == SAVE_VERSION and owner['view']['inventory'] == states[19]['inventory']
assert owner['ranged'] == states[19]['statistics'] and owner['ranged']['attacks'] == 11
assert 'weapon' not in owner and 'aim' not in owner['view']
assert len(r['images']) == 13
images = []
with Image.open(ROOT / 'assets/imported/Textures/Gui/Sights.png') as source:
    source = source.convert('RGBA')
    whites = [(x, y) for y in range(128) for x in range(128)
              if min(source.getpixel((x,y))) >= 245]
    sights_samples = whites[::max(1,len(whites)//100)]
for name in r['images']:
    file = ROOT / 'validation' / name
    with Image.open(file) as im:
        assert im.size == (1180, 720)
        roi = im.convert('RGB').crop((30, 666, 180, 710))
        mean = ImageStat.Stat(roi).mean
        # This course builds a granite floor (block 3), whose imported texture is gray.
        # Check the exposed floor, rather than assuming the brown soil of other courses.
        assert 80 < min(mean) <= max(mean) < 190 and max(mean) - min(mean) < 8
        assert len(roi.getcolors(1_000_000) or []) > 30
        stage = int(name.split(f'-dpi{a.dpi}-')[1].split('-')[0])
        if stage in [1, 7, 10, 13, 16]:
            rgb = im.convert('RGB')
            projected = states[stage]['sights_projected_physical']
            cx, cy = projected['center']
            size = projected['size']
            hits = 0
            for sx, sy in sights_samples:
                x = round(cx + ((sx+.5)/128-.5)*size)
                y = round(cy + ((sy+.5)/128-.5)*size)
                # Screenshot submission follows the recorded Update by a render frame;
                # tolerate antialiasing and a few pixels of the original moving aim.
                found = any(min(c) >= 230 and max(c)-min(c) < 20
                            for c in rgb.crop((x-4,y-4,x+5,y+5)).get_flattened_data())
                hits += found
            assert hits / len(sights_samples) > .8, (name, hits, len(sights_samples))
    images.append(dict(file=name, sha256=hashlib.sha256(file.read_bytes()).hexdigest()))
assert hashlib.sha256(binary.read_bytes()).hexdigest() == sha
result = dict(binary_sha256=sha, mode=a.mode, locale=a.locale, dpi=a.dpi,
              states=20, images=images, ordered_save_snapshot_barriers=20,
              attacks=11, bow_draw_fire_reload=True, crossbow_release=True,
              musket_hammer_ball_and_eight_buckshot=True, partial_cancel_retains_arrow=True,
              source_wear_normal_creative=True, sights_visible=True, gun_smoke_drawn=True,
              sights_physical_projection_and_pixels_verified=True,
              audio_sinks_observed=states[19]['audio_sinks_observed'],
              native_input_adapter=True, physical_input_claimed=False,
              post_runtime_core_inventory_or_camera_writes=False, source_framebuffer_parity_claimed=False,
              saved_inventory_and_statistics=True, no_stale_entity_commands=True)
(ROOT / 'validation' / f'{stem}-check.json').write_text(json.dumps(result, indent=2) + '\n', encoding='utf8')
print(json.dumps(dict(mode=a.mode, locale=a.locale, dpi=a.dpi, states=20, images=13, attacks=11)))

"""Private native geometry, cave lighting and host debug UI acceptance."""
import argparse, hashlib, json, os, shutil, subprocess, time
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--save-dir', type=Path, required=True)
args = parser.parse_args()
binary, output = args.binary.resolve(), args.save_dir.resolve()
assert output.is_relative_to(ROOT / 'target') and not output.exists()
output.mkdir(parents=True)
digest = hashlib.sha256(binary.read_bytes()).hexdigest()
env = os.environ.copy()
env.setdefault('WGPU_BACKEND', 'dx12')
env['PATH'] = os.pathsep.join([str(binary.parent / 'deps'), subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip(), env['PATH']])
records = []
for cave in (False, True):
    for locale, dpi in [('zh-CN', 1), ('en-US', 2)]:
        mode = 'cave' if cave else 'surface'
        case = output / f'{mode}-{locale}-dpi{dpi}'
        case.mkdir()
        started = time.time_ns()
        log_path = case / 'run.log'
        with log_path.open('wb') as log:
            command = [str(binary), '--capture-repair-cave' if cave else '--capture-repair-feedback', '--locale', locale, '--capture-hotbar-dpi', str(dpi), '--save-dir', str(case / 'world')]
            process = subprocess.Popen(command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
            try:
                deadline = time.monotonic() + 180
                while process.poll() is None:
                    assert b'panicked at' not in log_path.read_bytes(), f'Native panic: {log_path}'
                    if time.monotonic() > deadline:
                        raise subprocess.TimeoutExpired(command, 180)
                    time.sleep(.1)
                assert process.returncode == 0, f'Exit {process.returncode}: {log_path}'
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)
        report = ROOT / f'validation/repairs-{mode}.json'
        assert report.stat().st_mtime_ns >= started
        result = json.loads(report.read_bytes())
        assert result['saved'] and result['ordinary_input_and_picking']
        assert not result['post_runtime_core_session_camera_injection'] and not result['physical_input_claimed']
        expected = ['cave-dark', 'cave-torch', 'cave-torch-animated', 'cave-excavated'] if cave else ['gallery', 'debug-empty', 'debug-supplies-level2']
        assert [r['stage'] for r in result['records']] == expected
        for row in result['records']:
            path = ROOT / row['image']
            assert path.stat().st_mtime_ns >= started
            with Image.open(path) as im:
                assert im.size == (1180, 720)
            shutil.copy2(path, case / path.name)
        if cave:
            assert result['records'][0]['cave_light'] == 0
            assert result['records'][1]['cave_light'] >= 12
            assert result['dig_frames'] and result['dig_frames'][0]['below_top'] > 0
            first, second = (r['presentation'] for r in result['records'][1:3])
            assert first['rtt_ms'] is not None and second['rtt_ms'] is not None
            assert first['particles'] and second['particles'] and first['particles'] != second['particles']
        else:
            assert result['records'][-1]['level'] == 2
            with Image.open(case / 'repairs-gallery.png') as original:
                image = original.convert('RGB')
                # Dry ground in the repeatedly edited magma chunk must retain
                # its preceding authoritative daylight while new light settles.
                green_ground = 0
                for x, y in [(600, 330), (700, 340), (1150, 350)]:
                    r, g, b = image.getpixel((x, y))
                    green_ground += g > 30 and g > r * 1.2 and g > b * 1.2
                assert green_ground >= 2, 'Fluid updates flashed the dry ground black'
                # Concrete fixed-viewport regression: each heart must have a
                # continuous colored center, including at DPI 2.
                health, food = result['records'][0]['vital_bounds']
                physical_scale = 1180 / (850 / .7)
                for actual, logical in [(health['size'], [140, 16]), (food['size'], [135, 16])]:
                    assert all(abs(a - b * physical_scale) <= 1 for a, b in zip(actual, logical))
                left = health['center'][0] - health['size'][0] / 2
                center_y = round(health['center'][1])
                for i in range(10):
                    x = round(left + (7 + 14 * i) * physical_scale)
                    assert all(r > 100 and g < 30 and b < 8 for r, g, b in [image.getpixel((x + d, center_y)) for d in (-1, 0, 1)])
                # The complete fish bodies stay connected across their centers.
                food_left = round(food['center'][0] - food['size'][0] / 2)
                food_top = round(food['center'][1] - food['size'][1] / 2)
                mask = {(x, y) for y in range(food_top, food_top + round(food['size'][1])) for x in range(food_left - 1, food_left + round(food['size'][0]) + 1)
                        if (lambda c: c[0] > 35 and c[1] > c[0] * 1.07 and c[2] > c[1] * 1.05)(image.getpixel((x, y)))}
                bodies = 0
                while mask:
                    queue = [mask.pop()]
                    size = 0
                    while queue:
                        x, y = queue.pop()
                        size += 1
                        for dx in (-1, 0, 1):
                            for dy in (-1, 0, 1):
                                point = x + dx, y + dy
                                if point in mask:
                                    mask.remove(point)
                                    queue.append(point)
                    bodies += size > 8
                assert bodies == 9, f'Food .9 requires nine continuous lit fish, got {bodies}'
            # The source course uses the normal save prefix; retain exact evidence.
            saves = list((case / 'world').rglob('*.server.json'))
            assert len(saves) == 1
            stored = json.loads(saves[0].read_bytes())
            assert len(stored['chests']) == 5
        shutil.copy2(report, case / report.name)
        records.append(dict(mode=mode, locale=locale, dpi=dpi, screenshots=len(expected), saved=True))
        print(records[-1], flush=True)
assert hashlib.sha256(binary.read_bytes()).hexdigest() == digest
(output / 'report.json').write_text(json.dumps(dict(binary_sha256=digest, cases=records, scope='Native local authority, synthetic normal inputs; no physical-input or original-framebuffer parity claim.'), indent=2) + '\n', encoding='utf-8')

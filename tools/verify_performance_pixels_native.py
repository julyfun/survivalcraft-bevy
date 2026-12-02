"""Check original debug glyph pixels in actual GPU frames across resize and DPI."""
import argparse, hashlib, json, os, shutil, subprocess, time
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
exe, output = a.binary.resolve(), a.save_dir.resolve()
assert output.is_relative_to(ROOT / 'target') and not output.exists()
output.mkdir(parents=True)
sha = hashlib.sha256(exe.read_bytes()).hexdigest()
font = json.loads((ROOT / 'src/data/debug-font24.json').read_bytes())[0]
raw = bytes(v for count, v in font['alpha_rle'] for _ in range(count))
atlas = Image.frombytes('L', (font['font']['texture_width'], font['font']['texture_height']), raw)
env = os.environ.copy()
env.setdefault('WGPU_BACKEND', 'dx12')
env['PATH'] = os.pathsep.join([str(exe.parent / 'deps'), subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip(), env['PATH']])
runs = []
for locale, dpi, ui in [('zh-CN', 1, .7), ('en-US', 1.25, .7), ('zh-CN', 1.5, 1), ('en-US', 2, .5)]:
    case = output / f'{locale}-dpi{dpi}-ui{ui}'
    case.mkdir()
    started = time.time_ns()
    log_path = case / 'run.log'
    with log_path.open('wb') as log:
        proc = subprocess.Popen([str(exe), '--capture-performance', '--locale', locale, '--capture-hotbar-dpi', str(dpi), '--ui-scale', str(ui), '--save-dir', str(case / 'world')], cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
        try:
            proc.wait(timeout=150)
            assert proc.returncode == 0, f'Native exit {proc.returncode}: {log_path}'
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
    report = ROOT / 'validation/performance-pixels.json'
    assert report.stat().st_mtime_ns >= started
    rows = json.loads(report.read_bytes())
    assert [r['resolution'] for r in rows] == [[1180, 720], [1920, 1080], [1180, 720]]
    checked = 0
    for row in rows:
        assert row['font'] == 0 and not row['shadow'] and row['background_alpha'] == 0
        assert not row['world_or_camera_injection']
        scale = round(min(4, max(1, row['root_scale'])))
        assert abs(row['font_scale'] * row['root_scale'] - scale) < .00001
        path = ROOT / row['image']
        assert path.stat().st_mtime_ns >= started
        with Image.open(path) as frame:
            assert frame.size == tuple(row['resolution'])
            frame = frame.convert('RGB')
            for glyph in row['glyphs']:
                assert 'Nearest' in glyph['sampler']
                rect = tuple(round(v) for v in glyph['rect'])
                size = ((rect[2] - rect[0]) * scale, (rect[3] - rect[1]) * scale)
                assert all(abs(v - expected) < .01 for v, expected in zip(glyph['size'], size)), glyph
                assert all(abs(v - round(v)) < .01 for v in glyph['min']), glyph
                x, y = map(round, glyph['min'])
                mask = atlas.crop(rect).resize(size, Image.Resampling.NEAREST)
                for yy in range(size[1]):
                    for xx in range(size[0]):
                        if mask.getpixel((xx, yy)) == 255:
                            assert min(frame.getpixel((x + xx, y + yy))) >= 253, f'Glyph pixel lost at {(x+xx,y+yy)} in {path}'
                            checked += 1
        shutil.copy2(path, case / path.name)
    shutil.copy2(report, case / report.name)
    runs.append(dict(locale=locale, dpi=dpi, ui_scale=ui, screenshots=3, checked_original_ink_pixels=checked, integer_physical_scale=True))
    print(runs[-1], flush=True)
assert hashlib.sha256(exe.read_bytes()).hexdigest() == sha
(output / 'report.json').write_text(json.dumps(dict(binary_sha256=sha, cases=runs), indent=2) + '\n', encoding='utf8')

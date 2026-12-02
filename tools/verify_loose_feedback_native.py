"""Fresh private native dark drops, neighbor-triggered falling and HUD acceptance."""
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
env = os.environ.copy()
env.setdefault('WGPU_BACKEND', 'dx12')
env['PATH'] = os.pathsep.join([str(exe.parent / 'deps'), subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip(), env['PATH']])
runs = []
for locale, dpi in [('zh-CN', 1), ('en-US', 2)]:
    case = output / f'{locale}-dpi{dpi}'
    case.mkdir()
    started = time.time_ns()
    log_path = case / 'run.log'
    with log_path.open('wb') as log:
        proc = subprocess.Popen([str(exe), '--capture-loose-feedback', '--locale', locale, '--capture-hotbar-dpi', str(dpi), '--save-dir', str(case / 'world')], cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
        try:
            deadline = time.monotonic() + 160
            while proc.poll() is None:
                assert b'panicked at' not in log_path.read_bytes(), f'Native panic: {log_path}'
                if time.monotonic() > deadline:
                    raise subprocess.TimeoutExpired(proc.args, 160)
                time.sleep(.1)
            assert proc.returncode == 0, f'Exit {proc.returncode}: {log_path}'
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
    report = ROOT / 'validation/loose-feedback.json'
    assert report.stat().st_mtime_ns >= started
    r = json.loads(report.read_bytes())
    assert r['saved'] and r['ordinary_inputs'] and not r['post_runtime_state_injection']
    assert [x['stage'] for x in r['records']] == ['dark', 'falling', 'landed', 'torch']
    for row in r['records']:
        path = ROOT / row['image']
        assert path.stat().st_mtime_ns >= started
        with Image.open(path) as im:
            assert im.size == (1180, 720)
        shutil.copy2(path, case / path.name)
        hud = row['hud']
        assert abs(hud['row_center'][0] - 590) <= 1
        assert all(abs(actual - logical * hud['physical_scale']) <= 1 for actual, logical in zip(hud['temperature_size'], [50, 14]))
        assert hud['temperature_center'][0] < 590 < hud['level_center'][0] + hud['level_size'][0] / 2
        assert hud['performance_font'] == 0 and hud['performance_background_alpha'] == 0 and not hud['performance_shadow']
        assert 'FPS ' in hud['performance_text'] and 'NET ' in hud['performance_text']
        assert '%' not in row['selected_text']['value']
        assert row['selected_text']['shadow_offset'] == [1, 1]
    def colors(stage, value):
        row = r['records'][stage]
        ids = {p['id'] for p in row['pickables'] if p['value'] == value}
        matches = [d['colors'] for d in row['drops'] if d['id'] in ids]
        assert len(matches) == 1 and matches[0], (stage, value, matches)
        return matches[0]
    for value in (3, 9):
        dark, lit = colors(0, value), colors(3, value)
        assert max(max(c[:3]) for c in dark) < 30
        assert max(max(c[:3]) for c in lit) > max(max(c[:3]) for c in dark) * 2
    for value in (132, 248):
        dark = colors(0, value)
        assert max(max(c[:3]) for c in dark) > 150, 'Original emissive vertices must remain visible'
    frames = r['motion']
    assert any(f['authority'] for f in frames) and any(f['settled'] for f in frames)
    shown = [f for f in frames if f['moving']]
    assert len(shown) >= 5
    positions = [f['moving'][0]['position'][1] for f in shown]
    assert max(positions) - min(positions) > 1.5
    assert all(y <= x + .0001 for x, y in zip(positions, positions[1:])), 'Falling position must not reverse'
    assert all(f['moving'][0]['colors'] for f in shown)
    assert all(10 <= max(max(c[:3]) for c in f['moving'][0]['colors']) < 30 for f in shown), 'Dark fall flashed bright or black'
    same_tick = sum(x['tick'] == y['tick'] and x['moving'][0]['position'] != y['moving'][0]['position'] for x, y in zip(shown, shown[1:]))
    assert same_tick >= 3, 'Moving blocks must interpolate between network ticks'
    landing = [f for f in frames if f['settled'] and f['moving']]
    assert len(landing) >= 3, 'Preserve the dynamic model during static mesh handoff'
    assert r['records'][2]['moving'] == []
    saves = list((case / 'world').rglob('*.server.json'))
    assert len(saves) == 1
    saved = json.loads(saves[0].read_bytes())
    assert saved['version'] == 15 and saved['moving_blocks']['sets'] == []
    shutil.copy2(report, case / report.name)
    runs.append(dict(locale=locale, dpi=dpi, screenshots=4, moving_frames=len(shown), sub_tick_pairs=same_tick, landing_handoff_frames=len(landing), dark_drops_and_emissive=True))
    print(runs[-1], flush=True)
assert hashlib.sha256(exe.read_bytes()).hexdigest() == sha
(output / 'report.json').write_text(json.dumps(dict(binary_sha256=sha, cases=runs, scope='Actual native GPU/local authority, synthetic ordinary inputs; no physical-input or original-framebuffer parity claim.'), indent=2) + '\n', encoding='utf8')

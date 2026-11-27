"""Check original furnace evidence integrity, exercised outcomes and optional repeat export."""
import argparse
import gzip
import hashlib
import json
import math
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--compare-other', type=Path)
parser.add_argument('--compare-presentation', type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
directory = root / 'tests/fixtures/furnace24'
manifest = json.loads((directory / 'manifest.json').read_bytes())
raw = gzip.decompress((directory / 'reference.json.gz').read_bytes())
assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
data = json.loads(raw)
metadata = json.loads((root / 'src/data/furnace24.json').read_bytes())
assert data['format'] == manifest['format'] == metadata['format'] == 'FU24/1'
assert data['assemblies'] == manifest['assemblies'] == metadata['assemblies']
assert data['assemblies']['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert len(data['cases']) == manifest['cases'] == 160
assert sum(len(c['frames']) for c in data['cases']) == manifest['operations'] == 50905
assert len(data['probes']) == manifest['probes'] == 3624
assert len(data['capacities']) == manifest['capacity_items'] == 2620
assert len(metadata['fuels']) == 1024
cases = {c['name']: c for c in data['cases']}
for i, fuel in enumerate(metadata['fuels']):
    if fuel['heat'] > 0:
        assert f'fuel_{i}' in cases
for case in data['cases']:
    for frame in case['frames']:
        assert frame['error'] is None or frame['op'][0] == 'add'
        state = frame['state']
        assert all(math.isfinite(state[k]) and state[k] >= 0 for k in ['heat', 'fire', 'progress'])
        assert 0 <= state['progress'] <= 1
        assert (state['cell'] & 1023) in [64, 65]
iron = cases['iron_two_batches']['frames']
assert iron[199]['state']['slots'][3][1] == 0
assert iron[200]['state']['slots'][3] == [40, 1]
assert iron[401]['state']['slots'][3] == [40, 2]
assert iron[-1]['state']['slots'][2] == [22, 1]  # one coal for both batches
assert all(f['state']['heat'] == 0 for f in cases['wood_weak_fuel']['frames'])
reload = cases['reload_resets_progress']['frames']
assert reload[99]['state']['progress'] > 0
assert reload[100]['op'] == ['reload'] and reload[100]['state']['progress'] == 0
assert reload[100]['state']['fire'] == reload[99]['state']['fire'] > 0
assert cases['fuel_105']['frames'][-1]['state']['explosions'] == [dict(pressure=60.0, incendiary=False)]
if args.compare_other:
    other = args.compare_other
    assert (other / 'reference.json').read_bytes() == raw
    assert (other / 'reference.json.gz').read_bytes() == (directory / 'reference.json.gz').read_bytes()
    assert json.loads((other / 'manifest.json').read_bytes()) == manifest
presentation = json.loads((directory / 'presentation-manifest.json').read_bytes())
assert presentation['format'] == 'FP24/1'
assert presentation['meshes'] == 4 and presentation['placements'] == 420
assert presentation['fire_frames'] == 240 and presentation['fire_particle_states'] == 24000
assert presentation['egg_aliases'] == 212
for name, expected in presentation['sha256'].items():
    assert hashlib.sha256((directory / name).read_bytes()).hexdigest() == expected
assert (directory / 'presentation.json').read_bytes() == (root / 'src/data/furnace-shapes24.json').read_bytes()
if args.compare_presentation:
    for name in list(presentation['sha256']) + ['fire.json', 'presentation-manifest.json']:
        assert (args.compare_presentation / name).read_bytes() == (directory / name).read_bytes(), name
print(json.dumps(dict(cases=manifest['cases'], operations=manifest['operations'],
                      dynamic_recipe_probes=manifest['probes'], capacity_items=manifest['capacity_items'],
                      reference_sha256=manifest['sha256'], repeat_equal=bool(args.compare_other), presentation=presentation, presentation_repeat_equal=bool(args.compare_presentation)), indent=2))

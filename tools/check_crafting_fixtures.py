"""Check original crafting metadata, recorded operations and independent repeat exports."""
import argparse
import hashlib
import json
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument('--compare-other', type=Path)
args = p.parse_args()
root = Path(__file__).resolve().parents[1]
directory = root / 'tests/fixtures/crafting24'
raw = (directory / 'reference.json').read_bytes()
data = json.loads(raw)
manifest = json.loads((directory / 'manifest.json').read_bytes())
recipes = json.loads((root / 'src/data/crafting-recipes24.json').read_bytes())
assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
assert data['format'] == manifest['format'] == 'CT24/1'
assert len(recipes['recipes']) == manifest['recipes'] == 594
assert len(data['probes']) == manifest['probes'] == 6534
assert len(data['cases']) == manifest['cases'] == 9
assert sum(len(c['frames']) for c in data['cases']) == manifest['operations'] == 2022
assert recipes['assemblies'] == manifest['assemblies'] == data['assemblies']
assert manifest['assemblies']['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
for case in data['cases']:
    assert len(case['initial']['bag']) == 26
    assert len(case['initial']['table']) == case['size']**2+2
    for frame in case['frames']:
        assert len(frame['bag']) == 26 and len(frame['table']) == case['size']**2+2
        assert frame['error'] in (None, 'Cannot add slot items.')
if args.compare_other:
    assert raw == (args.compare_other / 'reference.json').read_bytes(), 'Original crafting export changed'
print(json.dumps(manifest, indent=2))

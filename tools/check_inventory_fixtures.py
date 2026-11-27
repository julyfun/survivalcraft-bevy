"""Verify immutable assembly fixtures and compare an independently re-exported set."""
import argparse
import hashlib
import json
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('--compare-other', type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
directory = root / 'tests/fixtures/inventory24'
data = (directory / 'reference.json').read_bytes()
manifest = json.loads((directory / 'manifest.json').read_bytes())
assert hashlib.sha256(data).hexdigest() == manifest['sha256']
fixture = json.loads(data)
assert fixture['format'] == manifest['format'] == 'I24/1'
assert len(fixture['cases']) == manifest['cases'] == 8
assert sum(len(c['frames']) for c in fixture['cases']) == manifest['operations'] == 1036
assert len(fixture['damage']) == manifest['damage_samples'] == 10500
assert fixture['assemblies'] == manifest['assemblies']
assert manifest['assemblies']['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
for case in fixture['cases']:
    for frame in case['frames']:
        assert len(frame['slots']) == 26
        assert frame['error'] in (None, 'Cannot add slot items.')
if args.compare_other:
    assert data == (args.compare_other / 'reference.json').read_bytes(), 'Original export is not byte-identical'
print(json.dumps(manifest, indent=2))

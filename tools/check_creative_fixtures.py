"""Verify original creative catalog/operation provenance and repeat export equality."""
import argparse
import hashlib
import json
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--compare-other', type=Path)
args = p.parse_args()
root = Path(__file__).resolve().parents[1]
directory = root / 'tests/fixtures/creative24'
raw = (directory / 'reference.json').read_bytes()
catalog_raw = (root / 'src/data/creative24.json').read_bytes()
manifest = json.loads((directory / 'manifest.json').read_bytes())
data, catalog = json.loads(raw), json.loads(catalog_raw)
assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
assert hashlib.sha256(catalog_raw).hexdigest() == manifest['catalog_sha256']
assert data['format'] == catalog['format'] == manifest['format'] == 'CI24/1'
assert len(catalog['entries']) == manifest['entries'] == 1596
assert len(data['frames']) == manifest['operations'] == 2023
assert data['assemblies'] == catalog['assemblies'] == manifest['assemblies']
assert catalog['open_slots'] == 26 and catalog['non_duplicable'] == [186, 188]
assert len(catalog['categories']) == 16
assert all(e['category'] in catalog['categories'] and 0 <= e['texture_slot'] < 256 for e in catalog['entries'])
assert all(f['error'] is None and len(f['slots']) == 26 for f in data['frames'])
if args.compare_other:
    assert raw == (args.compare_other / 'reference.json').read_bytes()
    other = json.loads((args.compare_other / 'manifest.json').read_bytes())
    assert manifest == other
print(json.dumps(dict(entries=1596, operations=2023, sha256=manifest['sha256'], catalog_sha256=manifest['catalog_sha256'], repeat_equal=bool(args.compare_other))))

"""Check original bucket/ray provenance, standalone meshes and repeat export."""
import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXE = '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
RAW = '42228f5f73849ece8a2f82cccd556b0b7e54904a5d3a5a0d1cf42801a9a4ce79'


def check(path):
    raw = (path/'reference.json').read_bytes()
    r = json.loads(raw)
    m = json.loads((path/'manifest.json').read_bytes())
    assert hashlib.sha256(raw).hexdigest() == m['sha256'] == RAW
    assert r['format'] == m['format'] == 'BK24/1' and r['version'] == '2.4.40.8'
    assert r['assemblies'] == m['assemblies'] and r['assemblies']['Survivalcraft.exe'] == EXE
    for name, digest in r['assemblies'].items():
        source = ROOT/('target/reference-runtime' if name.endswith(('.dll', '.exe')) else 'assets/imported')/name
        assert source.is_file() and hashlib.sha256(source.read_bytes()).hexdigest() == digest
    assert len(r['metadata']) == 1024
    assert len(r['rays']) == m['rays'] == 1260
    assert len(r['cases']) == m['cases'] == 27
    assert len(r['attached_boxes']) == m['attached_boxes'] == 48
    assert len({ray['name'] for ray in r['rays']}) == len(r['rays'])
    assert all(ray['result']['kind'] in ('miss', 'terrain') for ray in r['rays'])
    for model in r['bucket_meshes']:
        assert model['id'] in (90, 91, 93) and model['draw_scale'] == 2
        assert len(model['indices']) % 3 == 0
        assert all(0 <= i < len(model['vertices']) for i in model['indices'])
        assert all(0 <= v['face'] < 6 for v in model['vertices'])
    assert [len(m['vertices']) for m in r['bucket_meshes']] == [198, 214, 214]
    assert [len(m['indices']) for m in r['bucket_meshes']] == [564, 612, 612]
    assert json.loads((ROOT/'src/data/bucket-models24.json').read_bytes())['meshes'] == r['bucket_meshes']
    assert json.loads((ROOT/'src/data/fluid-interaction24.json').read_bytes())['shapes'] == r['attached_boxes']
    print(f'Validated BK24/1: 1260 rays / 27 uses / 48 attached boxes / 3 item meshes / {RAW}.')
    return raw


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--compare-other', type=Path)
    args = p.parse_args()
    raw = check(ROOT/'tests/fixtures/buckets24')
    if args.compare_other:
        assert raw == check(args.compare_other)
        print('Repeated original exports are byte-identical.')

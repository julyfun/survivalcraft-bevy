"""Freeze source evidence and keep the sleep gate separate from live gameplay."""
import gzip
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = '87267da'


def original(path):
    return subprocess.check_output(['git', 'show', f'{BASE}:{path}'], cwd=ROOT)


def normalized(raw):
    return raw.replace(b'\r\n', b'\n')


fixture = ROOT / 'tests/fixtures/sleep24'
raw = gzip.decompress((fixture / 'reference.json.gz').read_bytes())
source = json.loads(raw)
manifest = json.loads((fixture / 'manifest.json').read_bytes())
assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
for directory in ['sleep-reference', 'sleep-repeat']:
    for name in ['reference.json.gz', 'manifest.json']:
        assert (ROOT / 'target' / directory / name).read_bytes() == (fixture / name).read_bytes()
    assert (ROOT / 'target' / directory / 'reference.json').read_bytes() == raw
assert source['format'] == 'SLEEP24/1'
assert len(source['traces']) == 24 and sum(len(t['frames']) for t in source['traces']) == 25100
assert len(source['eligibility']) == 43 and len(source['suitability']) == 1024
assert len(source['boundaries']) == 12 and len(source['time_policy']) == 10 and len(source['spawn']) == 6
assert len(source['torch']) == 5 and sum(len(v['rays']) for v in source['torch']) == 270
for name, sha in source['assemblies'].items():
    path = ROOT / 'target/reference-runtime' / name
    if not path.is_file():
        path = ROOT / 'assets/imported' / name
    assert hashlib.sha256(path.read_bytes()).hexdigest() == sha
for name, sha in source['assets'].items():
    assert hashlib.sha256((ROOT / 'assets/imported' / name).read_bytes()).hexdigest() == sha
assert json.loads((ROOT / 'src/data/torch-collision24.json').read_bytes()) == [v['boxes'] for v in source['torch']]
rea = json.loads((ROOT / 'validation/sleep-rea-evidence.json').read_bytes())
assert len(rea['methods']) == 322
assert all(m['status'] == 'present' and not m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state'] == 'complete' and not a['coverage']['issues'] and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
count = 0
for name in subprocess.check_output(['git', 'ls-tree', '-r', '--name-only', BASE], cwd=ROOT, text=True).splitlines():
    if name.startswith(('tests/fixtures/', 'src/data/')):
        assert original(name) == (ROOT / name).read_bytes(), name
        count += 1
for name in ['Cargo.toml', 'Cargo.lock', '.cargo/config.toml', 'src/authority.rs', 'src/server.rs', 'src/client.rs', 'src/wire.rs', 'src/protocol.rs', 'src/health_server.rs', 'src/metabolism_server.rs', 'src/sickness_server.rs', 'src/world_menu.rs', 'src/ui.rs']:
    assert normalized(original(name)) == normalized((ROOT / name).read_bytes()), name
main = normalized((ROOT / 'src/main.rs').read_bytes())
for module in ['player_spawn', 'sleep', 'sleep_parity']:
    main = main.replace(f'#[cfg(test)]\nmod {module};\n'.encode(), b'')
main = main.replace(b'mod torch;\n', b'')
assert main == normalized(original('src/main.rs'))
hook = b'    if let Some(boxes) = crate::torch::boxes(value) {\n        return boxes;\n    }\n'
assert normalized((ROOT / 'src/shapes.rs').read_bytes()).replace(hook, b'') == normalized(original('src/shapes.rs'))
for name in ['sleep', 'player_spawn', 'torch']:
    body = (ROOT / f'src/{name}.rs').read_text(encoding='utf8')
    assert all(word not in body for word in ['KeyCode', 'MouseButton', 'WindowEvent', 'PrimaryWindow', 'Fluent', 'Localized', 'bevy::render'])
report = dict(format='SLEEP-SOURCE-GATE/1', protocol=32, sleep_runtime_integrated=False,
              original_traces=24, original_frames=25100, eligibility_cases=43, block_suitability_fields=1024,
              strict_boundaries=12, time_policy_cases=10, respawn_searches=6, torch_variants=5, torch_rays=270,
              independent_exports_byte_equal=True, rea_complete_methods=322,
              historical_fixture_and_data_files_unchanged=count, source_full_scheduler_or_world_io_claimed=False,
              live_change='Generic torch collision/raycast boxes only', domain_device_ui_locale_dependencies=False)
(ROOT / 'validation/sleep-source-architecture.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf8')
print(json.dumps(report))

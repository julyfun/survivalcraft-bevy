"""Audit source-derived voltage editing and production runtime evidence."""
import gzip, hashlib, json, subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
BASE='4f225dd'
def git(*args,**kwargs):return subprocess.check_output(['git',*args],cwd=ROOT,**kwargs)
def read(p):return json.loads((ROOT/p).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
rows=[r.split(b' ',1) for r in git('ls-tree','-r','--format=%(objectname) %(path)',BASE).splitlines()]
frozen=[(h,p) for h,p in rows if p.startswith((b'src/data/',b'tests/fixtures/',b'validation/'))]
actual=git('hash-object','--no-filters','--stdin-paths',input=b'\n'.join(p for _,p in frozen)+b'\n').splitlines()
assert len(actual)==len(frozen)
line_endings=read('validation/voltage-editor-line-ending-audit.json')
crlf={r['file']:r for r in line_endings['existing_crlf_files']}
seen=set()
for (expected,p),current in zip(frozen,actual):
    if expected==current:continue
    name=p.decode();assert name in crlf and name.startswith('validation/'),p
    raw=(ROOT/name).read_bytes();assert sha(raw)==crlf[name]['current_raw_sha256']
    normalized=raw.replace(b'\r\n',b'\n')
    assert hashlib.sha1(b'blob '+str(len(normalized)).encode()+b'\0'+normalized).hexdigest().encode()==expected,p
    seen.add(name)
assert seen==set(crlf)

for p in ['Cargo.toml','Cargo.lock','.cargo/config.toml','rust-toolchain.toml','src/server.rs','src/save.rs']:
    assert git('diff',BASE,'--',p)==b'',p
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/voltage-editor24/reference.json.gz').read_bytes())
m=read('tests/fixtures/voltage-editor24/manifest.json');assert sha(raw)==m['sha256']
source=json.loads(raw)
assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert len(source['items'])==384 and len(source['world'])==18
assert sum(len(r['frames']) for r in source['world'])==540
assert 'Widgets/SliderContents.xml' in source['assets']
for d in ['voltage-editor-reference-final-v2','voltage-editor-reference-repeat-v2']:
    assert (ROOT/'target'/d/'reference.json').read_bytes()==raw
    assert read(f'target/{d}/manifest.json')==m
rea=read('validation/voltage-editor-rea-evidence.json')
assert len(rea['methods'])==227 and all(not r['truncated'] for r in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/voltage-editor-source-inventory.json')==dict(items=384,quantization=208,labels=16,editable_ids=10,drag_frames=11,differences=0)
assert read('validation/voltage-editor-source-world.json')['float_bits_topology_queue_terrain_differences']==0
items=read('validation/voltage-editor-authority-items.json');world=read('validation/voltage-editor-authority-world.json')
reach=read('validation/voltage-editor-authority-rejections.json');bodies=read('validation/voltage-editor-authority-body-occlusion.json')
assert len(items)==4 and len(world)==12 and len(reach)==8 and len(bodies)==4
assert all(not r['post_runtime_state_injection'] for r in items+world+reach+bodies)
assert all(r['actual_runtime_restart'] and r['post_restart_edit_rebuilds_graph'] and r['inventory_unchanged'] for r in world)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-voltage-editor-preview-v3.exe';binary_sha=sha(binary.read_bytes())
for p,h in [('survivalcraft-bevy-electricity-preview.exe','25744d7962c76312e7331ab5492d68c9f4ed04d798846e944dbea55cccdc2198'),('survivalcraft-bevy-logic-gates-preview.exe','0a40dd10443e5d8edabb867906669a1b7c677f6320c29f9209089507fd1d6941'),('survivalcraft-bevy-ranged-preview-v3.exe','2771a5b66490f260ac7bb4863fc88982da341bce2ea637e41a410f8595f27bb8')]:
    assert sha((binary.parent/p).read_bytes())==h
cli=read('validation/voltage-editor-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==5 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
    server=read(f'validation/voltage-editor-server-{mode}.json')
    assert server['protocol']==37 and server['save_version']==7 and server['binary_sha256']==binary_sha
    assert server['actual_restart_rebuilds_graph'] and server['post_restart_edit_and_switch'] and server['stale_item_and_world_rejected']
    assert server['server_processes']==server['independent_tcp_clients']==2
    for locale,dpi in [('en-US',1),('zh-CN',2)]:
        name=f'voltage-editor-native-{mode}-{locale}-dpi{dpi}'
        native=read(f'validation/{name}.json');check=read(f'validation/{name}-check.json')
        assert check['binary_sha256']==binary_sha and len(native['states'])==20
        assert check['visible_thumb_buttons_and_localized_labels'] and check['centered_500x300_frame'] and len(check['pixel_checked_stages'])==12
        assert not native['physical_input_claimed'] and not native['post_runtime_authority_or_camera_writes']
        for r in native['states']:
            assert r['render']['ready'] and r['tick']>r['snapshot_after_save']
            p=ROOT/'validation'/r['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n')
            images.append(dict(file=r['image'],sha256=sha(p.read_bytes())))
assert '236 passed; 0 failed; 0 ignored' in (ROOT/'target/voltage-editor-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/voltage-editor-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
production=(ROOT/'src/voltage_editor.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
assert all(v not in production for v in ['KeyCode','WindowEvent','Fluent','AssetServer','std::fs','serde_json'])
report=dict(base=BASE,frozen_files=len(frozen),historical_crlf_files_kept=len(crlf),protected_save_unchanged=True,protocol=37,max_save_version=7,binary_sha256=binary_sha,source_items=384,source_world_frames=540,authority_cases=28,actual_runtime_restarts=12,native_states=80,independent_server_processes=4,tests=236,images=images,complete_electrical_system_or_visual_parity_claimed=False)
(ROOT/'validation/voltage-editor-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps({k:v for k,v in report.items() if k!='images'}))

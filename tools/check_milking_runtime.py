"""Audit original behavior, live authority, native input and preserved history."""
import gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/converters-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('5ca6f91')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/milking24/reference.json.gz').read_bytes());m=read('tests/fixtures/milking24/manifest.json');assert sha(raw)==m['sha256']
for d in ['milking-reference-final','milking-reference-final-repeat']:assert (ROOT/'target'/d/'reference.json').read_bytes()==raw
source=json.loads(raw);assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert source['profiles']==read('src/data/milking24.json') and len(source['profiles'])==77
assert len(source['traces'])==12 and sum(len(t['frames']) for t in source['traces'])==144
assert len(source['herds'])==8 and sum(len(t['candidates']) for t in source['herds'])==80
assert len(source['uses'])==132
rea=read('validation/milking-rea-evidence.json');assert len(rea['methods'])==240 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/milking-source-rules.json')==dict(profiles=77,clock_frames=144,herd_candidates=80,differences=0)
assert read('validation/milking-bucket-source-parity.json')['actual_original_OnUse_rows']==132
lifecycle=read('validation/milking-authority-lifecycle.json');regen=read('validation/milking-authority-regeneration.json');herd=read('validation/milking-authority-herd.json')
assert list(map(len,[lifecycle,regen,herd]))==[4,2,4]
assert all(not r['post_runtime_state_injection'] for r in lifecycle+regen+herd)
assert all(r['actual_runtime_restart'] for r in lifecycle+regen)
assert all(r['full_milk_does_not_open_chest'] for r in lifecycle)
assert all(r['guard_normal_brain_attacks'] for r in herd)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-milking-preview-v1.exe';binary_sha=sha(binary.read_bytes())
old={'survivalcraft-bevy-electricity-preview.exe':'25744d7962c76312e7331ab5492d68c9f4ed04d798846e944dbea55cccdc2198','survivalcraft-bevy-logic-gates-preview.exe':'0a40dd10443e5d8edabb867906669a1b7c677f6320c29f9209089507fd1d6941','survivalcraft-bevy-ranged-preview-v3.exe':'2771a5b66490f260ac7bb4863fc88982da341bce2ea637e41a410f8595f27bb8','survivalcraft-bevy-voltage-editor-preview-v3.exe':'a9320eb56125d168acc521098ef30140bf604eda93108f1d271b152d9a310897','survivalcraft-bevy-delay-gates-preview-v1.exe':'006abd536cb01a8f6312ebc1ab0b79932cac59fb6d6ce3d2bb677c85952c8876','survivalcraft-bevy-stateful-electric-preview-v1.exe':'c31655eeded154fe74a40bbf830b85e4dfbfc9c9b327c4de45a6593f42edd9c0'}
old['survivalcraft-bevy-converters-preview-v1.exe']='6412eb48f3c32f512a691594d893271a52ed3730ff6539af54e844eadda33381'
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest
cli=read('validation/milking-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==7 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
    server=read(f'validation/milking-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==38 and server['save_version']==9
    assert server['server_processes']==server['independent_tcp_clients']==2 and server['actual_restart_keeps_cooldown'] and not server['post_runtime_state_injection']
    for locale,dpi in [('en-US',1),('zh-CN',2)]:
        prefix=f'milking-native-{mode}-{locale}-dpi{dpi}';native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json')
        assert check['binary_sha256']==binary_sha and check['states']==4 and check['save_snapshot_barriers']==4
        assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed'] and not check['pixel_parity_claimed']
        assert check['normal_milking'] and check['normal_hotbar_dry_retry'] and check['full_bucket_consumes_use']
        for row in native['states']:
            assert row['render']['ready'] and row['tick']>row['snapshot_after_save'];p=ROOT/'validation'/row['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n');images.append(dict(file=row['image'],sha256=sha(p.read_bytes())))
assert len(images)==16
assert '276 passed; 0 failed; 0 ignored' in (ROOT/'target/milking-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/milking-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
production=(ROOT/'src/milking.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
assert all(w not in production for w in ['WindowEvent','KeyCode','Fluent','AssetServer','std::fs','Runtime'])
assert 'reference.json.gz' not in production and 'tests/fixtures' not in production
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protocol=38,max_save_version=9,binary_sha256=binary_sha,source_clock_frames=144,source_herd_candidates=80,source_bucket_uses=132,rea_methods=240,authority_cases=10,actual_runtime_restarts=6,native_states=16,independent_server_processes=4,tests=276,images=images,whole_game_or_animal_system_complete=False)
(ROOT/'validation/milking-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps({k:v for k,v in report.items() if k!='images'}))

"""Audit original herd behavior, shared authority, native observation and history."""
import gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/milking-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('6bafac8')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/herding24/reference.json.gz').read_bytes());manifest=read('tests/fixtures/herding24/manifest.json');assert sha(raw)==manifest['sha256']
for d in ['herding-reference-final','herding-reference-final-repeat']:assert (ROOT/'target'/d/'reference.json').read_bytes()==raw
source=json.loads(raw);assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert len(source['profiles'])==41 and len(source['centers'])==35 and len(source['selector'])==15552 and len(source['periodic'])*12==3072
assert len(source['traces'])==36 and sum(len(t['frames']) for t in source['traces'])==8640
behavior=read('src/data/behavior24.json')['profiles'];assert sum(behavior[k]['walk'] and behavior[k]['look'] for k in source['profiles'])==36
rea=read('validation/herding-rea-evidence.json');assert len(rea['methods'])==84 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/herding-source-report.json')==dict(bit_differences=0,center_cases=35,frames=8640,periodic_flags=3072,profiles=41,selector_cases=15552,sounds=32,traces=36)
rejoin=read('validation/herding-authority-rejoin.json');isolated=read('validation/herding-authority-isolated.json')
assert len(rejoin)==4 and len(isolated)==2 and all(not r['post_runtime_state_injection'] for r in rejoin+isolated)
assert all(r['actual_runtime_restart'] and r['goal_reacquired'] and r['random_state_preserved'] and r['transient_goals_reset'] and r['normal_locomotion_travelled']>12 and r['final_distance']<10 and r['save_version']==7 for r in rejoin)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-herding-preview-v1.exe';binary_sha=sha(binary.read_bytes())
old={'survivalcraft-bevy-electricity-preview.exe':'25744d7962c76312e7331ab5492d68c9f4ed04d798846e944dbea55cccdc2198','survivalcraft-bevy-logic-gates-preview.exe':'0a40dd10443e5d8edabb867906669a1b7c677f6320c29f9209089507fd1d6941','survivalcraft-bevy-ranged-preview-v3.exe':'2771a5b66490f260ac7bb4863fc88982da341bce2ea637e41a410f8595f27bb8','survivalcraft-bevy-voltage-editor-preview-v3.exe':'a9320eb56125d168acc521098ef30140bf604eda93108f1d271b152d9a310897','survivalcraft-bevy-delay-gates-preview-v1.exe':'006abd536cb01a8f6312ebc1ab0b79932cac59fb6d6ce3d2bb677c85952c8876','survivalcraft-bevy-stateful-electric-preview-v1.exe':'c31655eeded154fe74a40bbf830b85e4dfbfc9c9b327c4de45a6593f42edd9c0'}
old['survivalcraft-bevy-converters-preview-v1.exe']='6412eb48f3c32f512a691594d893271a52ed3730ff6539af54e844eadda33381'
old['survivalcraft-bevy-milking-preview-v1.exe']='8efc4663371aae2f9b1984020e426046b11c71e73e3dcc5717b3f10d89f768cd'
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest
cli=read('validation/herding-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==7 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
    server=read(f'validation/herding-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==38 and server['save_version']==7
    assert server['server_processes']==server['independent_tcp_clients']==2 and server['actual_restart_rebuilds_herd_goal'] and server['normal_locomotion_travelled']>12 and server['final_distance']<10 and not server['post_runtime_state_injection']
    for locale,dpi in [('en-US',1),('zh-CN',2)]:
        prefix=f'herding-native-{mode}-{locale}-dpi{dpi}';native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json')
        assert check['binary_sha256']==binary_sha and check['states']==3 and check['save_snapshot_barriers']==3
        assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed'] and not check['pixel_parity_claimed']
        assert check['normal_active_input_only'] and check['normal_herd_locomotion'] and check['inventory_unchanged']
        for row in native['states']:
            assert row['render']['ready'] and row['tick']>row['snapshot_after_save'];p=ROOT/'validation'/row['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n');images.append(dict(file=row['image'],sha256=sha(p.read_bytes())))
assert len(images)==12
assert '282 passed; 0 failed; 0 ignored' in (ROOT/'target/herding-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/herding-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
production=(ROOT/'src/herding.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
assert all(w not in production for w in ['WindowEvent','KeyCode','Fluent','AssetServer','std::fs','Core','Runtime','tests/fixtures'])
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protocol=38,max_save_version=9,course_save_version=7,binary_sha256=binary_sha,source_frames=8640,source_center_cases=35,source_periodic_flags=3072,source_selector_cases=15552,source_sound_outputs=32,ground_templates_integrated=36,rea_methods=84,authority_cases=6,actual_runtime_restarts=4,native_states=12,independent_server_processes=4,tests=282,images=images,whole_game_or_animal_system_complete=False)
(ROOT/'validation/herding-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps({k:v for k,v in report.items() if k!='images'}))

"""Audit flightless random-feed, original models, shared authority and immutable history."""
import ast,gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/eating-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('0e237a4')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
def source(folder,dirs,digest):
 raw=gzip.decompress((ROOT/f'tests/fixtures/{folder}/reference.json.gz').read_bytes());assert sha(raw)==read(f'tests/fixtures/{folder}/manifest.json')['sha256']==digest
 for d in dirs:assert (ROOT/f'target/{d}/reference.json').read_bytes()==raw
 s=json.loads(raw);assert s['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71';return s
r=source('random-feed24',['random-feed-reference-scheduler-fix','random-feed-reference-final-repeat'],'1c4bef0849ed3ac0a94bd27309f1b47e3d5d1c0838fe21bef179df896a9fde93')
b=source('flightless24',['flightless-reference-metadata-final','flightless-reference-metadata-final-repeat'],'e7fc1d7997bfa926f79b26f58c156d19022adec80c6162d39c96c4adbd6dab07')
assert r['profiles']==read('src/data/random-feed24.json')==dict(FlightlessBird=True,Ostrich=True,Cassowary=True)
assert b['metadata']==read('src/data/flightless24.json') and len(b['models'])==2
assert len(r['selector'])==1512 and len(r['traces'])==80 and sum(len(t['frames']) for t in r['traces'])==57600 and len(r['delays'])==4
assert len(b['traces'])==12 and sum(len(t['frames']) for t in b['traces'])==2160
rea=read('validation/random-feed-rea-evidence.json');assert len(rea['methods'])==175 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
rstate=read('validation/random-feed-source-state.json');assert rstate['bit_differences']==0 and rstate['frames']==57600 and rstate['sounds']==1976 and rstate['traces']==80
models=read('validation/flightless-source-report.json');assert models['differences']==[] and models['frames']==2160 and models['absolute_bone_matrices']==10800 and models['queued_sounds']==75 and models['maximum_scalar_error']==0
assert models['maximum_matrix_error']<=models['translation_tolerance'] and models['maximum_linear_matrix_error']<=models['linear_matrix_tolerance']
pecking=read('validation/random-feed-authority-pecking.json');kick=read('validation/random-feed-authority-kick.json')
assert len(pecking)==4 and len(kick)==2 and all(not r['post_runtime_state_injection'] for r in pecking+kick)
assert all(r['actual_runtime_restart'] and r['random_preserved'] and r['transient_reset'] and r['food_and_inventory_unchanged'] and r['replicas_have_pose'] for r in pecking)
assert all(r['player_killed_by_normal_kick'] and r['actual_delayed_callback'] and r['cleared_target_no_feed_goal'] for r in kick)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-random-feed-preview-v2.exe';binary_sha=sha(binary.read_bytes())
old={}
for node in ast.parse((ROOT/'tools/check_herding_runtime.py').read_text(encoding='utf8')).body:
 if isinstance(node,ast.Assign):
  for target in node.targets:
   if isinstance(target,ast.Name) and target.id=='old':old.update(ast.literal_eval(node.value))
   elif isinstance(target,ast.Subscript) and isinstance(target.value,ast.Name) and target.value.id=='old':old[ast.literal_eval(target.slice)]=ast.literal_eval(node.value)
old['survivalcraft-bevy-herding-preview-v1.exe']='24772b3b81de4262843bbcab4f826b1572a5fa8582adbc1c24e4e9bfbf7743a4'
old['survivalcraft-bevy-eating-preview-v1.exe']='089ebd71aa9cf1d66fc6535480ce65dd5fb3732d61d3164ed3634d25eb89d372'
old['survivalcraft-bevy-random-feed-preview-v1.exe']='fbb0ea89bfaea46e44b5479693f1be27a91f66b1e2d9b106804f16d7571fc147'
assert len(old)==11
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest
cli=read('validation/random-feed-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==7 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
 server=read(f'validation/random-feed-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==38 and server['save_version']==7
 assert server['server_processes']==server['independent_tcp_clients']==2 and server['actual_restart_reacquires'] and server['only_random_state_saved'] and server['inventory_unchanged'] and server['no_world_food_consumed'] and server['pose_replicated'] and server['no_sound_replay'] and not server['post_runtime_state_injection']
 for locale,dpi in [('en-US',1),('zh-CN',2)]:
  prefix=f'random-feed-follow-native-{mode}-{locale}-dpi{dpi}';native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json')
  assert check['binary_sha256']==binary_sha and check['states']==3 and check['save_snapshot_barriers']==3
  assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed'] and not check['pixel_parity_claimed']
  assert check['normal_ground_pecking'] and check['inventory_unchanged'] and check['renderer_ran']
  for row in native['states']:
   assert row['render']['ready'] and row['tick']>row['snapshot_after_save'];p=ROOT/'validation'/row['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n');images.append(dict(file=row['image'],sha256=sha(p.read_bytes())))
assert len(images)==12
assert '296 passed; 0 failed; 0 ignored' in (ROOT/'target/random-feed-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/random-feed-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
for file in ['random_feed','flightless']:
 production=(ROOT/f'src/{file}.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
 assert all(w not in production for w in ['WindowEvent','KeyCode','Fluent','AssetServer','std::fs','Core','Runtime','tests/fixtures'])
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protocol=38,max_save_version=9,course_save_version=7,binary_sha256=binary_sha,source_behavior_frames=57600,source_selector_cases=1512,source_callback_cases=4,source_sound_outputs=1976,source_model_frames=2160,source_bone_matrices=10800,source_model_sounds=75,rea_methods=175,metadata_templates=3,concrete_models=2,authority_cases=6,actual_runtime_restarts=4,native_states=12,independent_server_processes=4,tests=296,images=images,whole_game_or_animal_system_complete=False)
(ROOT/'validation/random-feed-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps({k:v for k,v in report.items() if k!='images'}))

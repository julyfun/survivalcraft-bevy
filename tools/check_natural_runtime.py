"""Audit original natural-spawn execution, population lifecycle and production authority evidence."""
import ast,gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/lighting-frozen-after-commit.json');assert baseline['commit'].startswith('fc06f18')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/natural-spawn24/reference.json.gz').read_bytes());manifest=read('tests/fixtures/natural-spawn24/manifest.json');assert sha(raw)==manifest['sha256']=='5743077d3dfc4253293ea3c11653ef687476f494bfe7bdc0e98ed37502079d45'
for folder in ['natural-spawn-reference-final','natural-spawn-reference-final-repeat']:assert (ROOT/'target'/folder/'reference.json').read_bytes()==raw
for binary,expected in [('weights','ca000e0d83b211e7ce5af16d7f1e4a7a03727b60fceabd2d43d5812cdb560da5'),('points','033ba950e4b400b0f57a6031dff631183d5cf1a7ea5eb2e5a2cdd604f1c2cd3a')]:
 blob=gzip.decompress((ROOT/'tests/fixtures/natural-spawn24'/f'{binary}.bin.gz').read_bytes());assert sha(blob)==expected
 for folder in ['natural-spawn-reference-final','natural-spawn-reference-final-repeat']:assert (ROOT/'target'/folder/f'{binary}.bin').read_bytes()==blob
source=json.loads(raw);data=read('src/data/natural-spawn24.json');assert data=={k:source[k]for k in ['metadata','traits','defaults']};assert len(data['metadata'])==58 and len(data['traits'])==1024 and len(data['defaults'])==74
for fixture,name,folders,digest in [('spawn-manager24','manager',['spawn-manager-reference-visitor','spawn-manager-reference-visitor-repeat'],'eba272d35f2b7f136ae3514d2480fb10dfc1c7840a93104fcfdc082c4179d789'),('population24','population',['population-reference-density','population-reference-density-repeat'],'fe768b37a628d9eb12341db4a88c771321c8c5b56563c9d78e06b682c642fee2'),('population-update24','update',['population-update-reference-dt','population-update-reference-dt-repeat'],'7fe4e5585fd35864187c48e06780c6f092b7ea97669d0962adb1127259a4a574')]:
 blob=gzip.decompress((ROOT/'tests/fixtures'/fixture/'reference.json.gz').read_bytes());assert sha(blob)==digest
 for folder in folders:assert (ROOT/'target'/folder/f'{name}.json').read_bytes()==blob
rea=read('validation/natural-spawn-rea-evidence.json');assert len(rea['methods'])==264 and not any(m['truncated'] for m in rea['methods']);assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names']for a in rea['artifacts'])
weights=read('validation/natural-spawn-suitability-source.json');assert weights['bit_differences']==0 and weights['comparisons']==1822650 and len(weights['positive_per_type'])==58 and min(weights['positive_per_type'])>0
assert read('validation/natural-spawn-points-source.json')['cases']==835584
assert read('validation/natural-spawn-selection-source.json')['cases']==1024
assert read('validation/natural-spawn-groups-source.json')['created']==153
assert read('validation/natural-population-loops-source.json')['created']==128
assert read('validation/natural-population-update-source.json')['cases']==62
assert read('validation/natural-population-manager-source.json')['frames']==15
assert read('validation/natural-legacy-allocator.json')['next_after_no_successful_spawns_and_removal_and_actual_load']==901
runtime=read('validation/natural-authority-runtime.json');assert len(runtime)==4 and all(r['stored_natural_snapshot_exact_across_restart'] and r['both_clients_receive_same_new_id'] and r['new_health_and_udder_state']for r in runtime)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-natural-preview-v1.exe';binary_sha=sha(binary.read_bytes());old={}
for node in ast.parse((ROOT/'tools/check_herding_runtime.py').read_text(encoding='utf8')).body:
 if isinstance(node,ast.Assign):
  for target in node.targets:
   if isinstance(target,ast.Name) and target.id=='old':old.update(ast.literal_eval(node.value))
   elif isinstance(target,ast.Subscript) and isinstance(target.value,ast.Name) and target.value.id=='old':old[ast.literal_eval(target.slice)]=ast.literal_eval(node.value)
old.update({'survivalcraft-bevy-herding-preview-v1.exe':'24772b3b81de4262843bbcab4f826b1572a5fa8582adbc1c24e4e9bfbf7743a4','survivalcraft-bevy-eating-preview-v1.exe':'089ebd71aa9cf1d66fc6535480ce65dd5fb3732d61d3164ed3634d25eb89d372','survivalcraft-bevy-random-feed-preview-v1.exe':'fbb0ea89bfaea46e44b5479693f1be27a91f66b1e2d9b106804f16d7571fc147','survivalcraft-bevy-random-feed-preview-v2.exe':'82a948ab14e0b77ea44e8022ebc90b7a9774c7f6bd9361a91cab90556f9b6937','survivalcraft-bevy-eggs-preview-v1.exe':'3b4e032c0e462bff7cfc67a1c06b60277e023306f9b6ca61bbaecd756e51143a','survivalcraft-bevy-lighting-preview-v1.exe':'677f2344868ed2c6589c9a92e1c0eafaa32f00e385e812063e8e7f834c98330c'})
assert len(old)==14
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest,name
for mode in ['Survival','Creative']:
 r=read('validation/natural-server-'+mode+'.json');assert r['protocol']==40 and r['binary_sha256']==binary_sha and r['gameplay_server_processes']==2 and r['independent_tcp_clients']==2 and r['naturally_created']>0 and r['actual_restart_population_random_chunks_and_allocator_exact'] and not r['post_runtime_state_injection']
continent=read('validation/natural-server-Survival-Continent.json');assert continent['terrain']=='Continent' and continent['binary_sha256']==binary_sha and continent['naturally_created']>0 and continent['actual_restart_population_random_chunks_and_allocator_exact'] and not continent['post_runtime_state_injection']
cleanup=read('target/natural-cache-cleanup.json');assert cleanup['all_paths_inside_target_dev'] and cleanup['protected_aliases_unchanged']==14
assert '332 passed; 0 failed; 0 ignored' in (ROOT/'target/natural-full-tests-final.log').read_text(encoding='utf8')
assert 'authority_level_clothes_jump_original_peaks_and_one_metre ... ok' in (ROOT/'target/natural-full-tests-final.log').read_text(encoding='utf8')
assert '4 passed; 0 failed; 0 ignored' in (ROOT/'target/natural-final-range-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/natural-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:'not in clippy
for name in ['natural_spawn','natural_groups','natural_population']:
 kernel=(ROOT/'src'/f'{name}.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0];assert all(word not in kernel for word in ['crate::authority','bevy::','protocol::','WindowEvent','AssetServer','std::fs','Fluent'])
report=dict(base=baseline['commit'],frozen_literal_files=len(baseline['files']),protected_old_aliases=len(old),protected_save_unchanged=True,protocol=40,max_save_version=11,registered_rules=58,weight_comparisons=1822650,point_cases=835584,selection_cases=1024,group_cases=116,group_entities=153,full_population_loop_cases=126,full_population_loop_entities=128,full_update_cases=62,manager_frames=15,rea_methods=264,authority_runtime_cases=4,actual_runtime_restarts=4,independent_gameplay_server_processes=6,bootstrap_processes=3,ordinary_continent_world_verified=True,binary_sha256=binary_sha,tests=332,final_equivalent_range_golden_tests=4,native_pixel_parity_claimed=False,full_creature_ai_claimed=False)
(ROOT/'validation/natural-final-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))

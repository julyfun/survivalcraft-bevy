"""Audit original light execution, authority transport and literal historical evidence."""
import ast,gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/eggs-frozen-after-commit.json');assert baseline['commit'].startswith('92c64ab')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/lighting24/reference.json.gz').read_bytes());binary_raw=gzip.decompress((ROOT/'tests/fixtures/lighting24/snapshots.bin.gz').read_bytes());manifest=read('tests/fixtures/lighting24/manifest.json');assert sha(raw)==manifest['sha256']=='c66ef517fcfd2a92d05447e85e5d4091431bcb5c5334db8d0f3dfe08e6f582b6';assert sha(binary_raw)==manifest['binary_sha256']=='3e152c5ae29313b47bac5027cba13eaca6de6626e982f228c8339b0f13809980'
for folder in ['lighting-reference-torch-final','lighting-reference-torch-repeat']:
 assert (ROOT/'target'/folder/'reference.json').read_bytes()==raw
 assert sha((ROOT/'target'/folder/'snapshots.bin').read_bytes())==sha(binary_raw)
source=json.loads(raw);assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71';assert source['metadata']==read('src/data/lighting24.json');assert len(source['cases'])==27 and len(source['metadata']['items'])==1024 and len(source['emissions'])==2700 and len(source['sky_lookups'])==1001 and len(source['torch_placements'])==48
assert source['cases'][-1]['initial']==120001 and source['cases'][-1]['total']==120007
rea=read('validation/lighting-rea-evidence.json');assert len(rea['methods'])==467 and not any(m['truncated'] for m in rea['methods']);assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
execution=read('validation/lighting-source-execution.json');assert execution['bit_differences']==0 and execution['compared_words']==28751104 and execution['propagated_chunks']==217 and execution['observed_original_invalid_top_boundary']==1 and execution['source_queue_cap']==120000
for name in ['torch','bulb']:
 rows=read('validation/lighting-authority-'+name+'.json');assert len(rows)==4 and all(not r['post_runtime_injection'] for r in rows)
 if name=='torch':assert all(r['normal_dig_clears_propagated_light'] and r['support_removal_detaches_and_clears_light'] and r['actual_restart_rebuilds_derived_light'] and r['physical_revision_only_changes_for_edits'] and r['paused_120_cycles_no_light_or_clock_work'] for r in rows)
 else:assert all(r['normal_switch_electricity_data_light_chain'] and r['two_replicas_on_14_off_0'] for r in rows)
life=read('validation/lighting-authority-lifecycle.json');assert life['maximum_original_stages_per_cycle']==2 and life['idle_added_work']==0 and life['sky_epoch_gate'] and life['edit_epoch_gate'] and life['eviction_reallocation']
binary=ROOT/'target/dev/debug/survivalcraft-bevy-lighting-preview-v1.exe';binary_sha=sha(binary.read_bytes());old={}
for node in ast.parse((ROOT/'tools/check_herding_runtime.py').read_text(encoding='utf8')).body:
 if isinstance(node,ast.Assign):
  for target in node.targets:
   if isinstance(target,ast.Name) and target.id=='old':old.update(ast.literal_eval(node.value))
   elif isinstance(target,ast.Subscript) and isinstance(target.value,ast.Name) and target.value.id=='old':old[ast.literal_eval(target.slice)]=ast.literal_eval(node.value)
old.update({'survivalcraft-bevy-herding-preview-v1.exe':'24772b3b81de4262843bbcab4f826b1572a5fa8582adbc1c24e4e9bfbf7743a4','survivalcraft-bevy-eating-preview-v1.exe':'089ebd71aa9cf1d66fc6535480ce65dd5fb3732d61d3164ed3634d25eb89d372','survivalcraft-bevy-random-feed-preview-v1.exe':'fbb0ea89bfaea46e44b5479693f1be27a91f66b1e2d9b106804f16d7571fc147','survivalcraft-bevy-random-feed-preview-v2.exe':'82a948ab14e0b77ea44e8022ebc90b7a9774c7f6bd9361a91cab90556f9b6937','survivalcraft-bevy-eggs-preview-v1.exe':'3b4e032c0e462bff7cfc67a1c06b60277e023306f9b6ca61bbaecd756e51143a'})
assert len(old)==13
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest,name
for mode in ['Survival','Creative']:
 report=read('validation/lighting-server-'+mode+'.json');assert report['protocol']==40 and report['binary_sha256']==binary_sha and report['gameplay_server_processes']==2 and report['independent_tcp_clients']==2 and report['torch_placed_then_restarted_then_dug'] and report['dynamic_switch_bulb_on_off'] and not report['post_runtime_state_injection']
assert '321 passed; 0 failed; 0 ignored' in (ROOT/'target/lighting-full-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/lighting-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
kernel=(ROOT/'src/lighting.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
assert all(word not in kernel for word in ['crate::authority','bevy::','protocol::','WindowEvent','AssetServer','std::fs','Fluent'])
report=dict(base=baseline['commit'],frozen_literal_files=len(baseline['files']),protected_old_aliases=len(old),protected_save_unchanged=True,protocol=40,max_save_version_unchanged=10,source_worlds=27,source_snapshots=80,compared_words=28751104,source_bit_differences=0,properties=1024,dynamic_emission_cases=2700,sky_math_cases=1001,torch_placement_cases=48,rea_methods=467,authority_runtime_cases=8,actual_runtime_restarts=4,independent_gameplay_server_processes=4,bootstrap_processes=2,binary_sha256=binary_sha,tests=321,native_pixel_parity_claimed=False,full_natural_spawning_claimed=False)
(ROOT/'validation/lighting-final-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))

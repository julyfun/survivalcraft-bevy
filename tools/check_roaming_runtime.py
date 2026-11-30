"""Audit original roaming execution and authoritative production/restart evidence."""
import ast,gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
def assignments(file):
 result={}
 for node in ast.parse((ROOT/file).read_text(encoding='utf8')).body:
  if isinstance(node,ast.Assign):
   for target in node.targets:
    if isinstance(target,ast.Name) and target.id=='old':result.update(ast.literal_eval(node.value))
    elif isinstance(target,ast.Subscript) and isinstance(target.value,ast.Name) and target.value.id=='old':result[ast.literal_eval(target.slice)]=ast.literal_eval(node.value)
  elif isinstance(node,ast.Expr) and isinstance(node.value,ast.Call) and isinstance(node.value.func,ast.Attribute) and isinstance(node.value.func.value,ast.Name) and node.value.func.value.id=='old' and node.value.func.attr=='update':result.update(ast.literal_eval(node.value.args[0]))
 return result
baseline=read('target/natural-frozen-after-commit.json');assert baseline['commit'].startswith('45eac5d') and len(baseline['files'])==3522
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
old=assignments('tools/check_herding_runtime.py');old.update(assignments('tools/check_natural_runtime.py'));old['survivalcraft-bevy-natural-preview-v1.exe']='0992bc3079f0501acd3d76170fcc33aa63833c207a44546a02d53947139e975d';assert len(old)==15,len(old)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-roaming-preview-v1.exe';binary_sha=sha(binary.read_bytes())
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest,name
raw=gzip.decompress((ROOT/'tests/fixtures/roaming24/reference.json.gz').read_bytes());manifest=read('tests/fixtures/roaming24/manifest.json');assert sha(raw)==manifest['sha256']=='ae49eff5d70ec956808a67503770c884624c64cadf26c6ff2b1063d808c5d802'
for folder in ['roaming-reference-height','roaming-reference-height-repeat']:assert (ROOT/'target'/folder/'reference.json').read_bytes()==raw
source=json.loads(raw);assert len(source['profiles'])==77 and source['profiles']==read('src/data/roaming24.json') and source['height_cache']==[64,64,95]
rea=read('validation/roaming-rea-evidence.json');assert len(rea['methods'])==487 and not any(m['truncated']for m in rea['methods']);assert all(a['coverage']['state']=='complete'and not a['selection']['unmatched_type_names']for a in rea['artifacts'])
for name,count,key in [('destinations',32,'cases'),('rays',7,'cases'),('state',960,'frames'),('coupled',1800,'frames')]:
 r=read('validation/roaming-'+name+'-source.json');assert r[key]==count and r['maximum_absolute_error']==0
assert read('validation/roaming-height-cache-source.json')['production_adapter_uses_derived_light_shafts']
assert read('validation/roaming-coupled-source.json')['original_body_water_turn_and_sway']
runtime=read('validation/roaming-authority-runtime.json');assert len(runtime)==4
for r in runtime:assert all(r[k]for k in ['actual_restart_retains_rng_ids_and_resets_only_transients','bird_airborne_and_fish_swimming','both_resume_autonomously','pause_80_cycles_no_clock_or_roam_draws','two_replicas_exact']) and r['save_version']==12 and not r['post_runtime_injection']
schema=read('validation/roaming-save-schema.json');assert schema['corruptions_rejected']==5 and schema['legacy10_and11_read'] and schema['library_and_load_headers_accept12']
assert len(read('validation/roaming-natural-runtime.json'))==4
for mode in ['Survival','Creative']:
 r=read('validation/roaming-server-'+mode+'.json');assert r['binary_sha256']==binary_sha and r['protocol']==40 and r['save_version']==12 and r['gameplay_server_processes']==2 and r['independent_tcp_clients']==2 and r['bootstrap_processes']==1
 assert all(r[k]for k in ['normal_idle_input_drives_flight_and_swimming','two_replica_ids_identical','actual_restart_retains_component_random_ids_and_body_positions','only_random_serialized_for_roaming_components','both_resume_autonomously']) and not r['post_runtime_injection']
tests=(ROOT/'target/roaming-full-tests-final.log').read_text(encoding='utf8');assert '340 passed; 0 failed; 0 ignored' in tests and 'authority_level_clothes_jump_original_peaks_and_one_metre ... ok' in tests
clippy=(ROOT/'target/roaming-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:'not in clippy
assert not (ROOT/'target/roaming-fmt.log').read_text(encoding='utf8').strip()
kernel=(ROOT/'src/creature_roaming.rs').read_text(encoding='utf8');assert all(word not in kernel for word in ['crate::authority','protocol::','WindowEvent','AssetServer','std::fs','Fluent'])
report=dict(base=baseline['commit'],frozen_literal_files=len(baseline['files']),protected_old_aliases=len(old),protected_save_unchanged=True,protocol=40,max_save_version=12,profiles=77,rea_methods=487,source_height_cache_queries=3,source_destinations=32,source_rays=7,source_state_frames=960,source_coupled_frames=1800,source_maximum_absolute_error=0,authority_runtime_cases=4,actual_runtime_restarts=4,independent_gameplay_server_processes=4,bootstrap_processes=2,tests=340,strict_clippy_and_fmt=True,binary_sha256=binary_sha,native_pixel_parity_claimed=False,full_creature_ai_claimed=False)
(ROOT/'validation/roaming-final-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))

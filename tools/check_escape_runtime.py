"""Audit original escape execution and authoritative production/restart evidence."""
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
baseline=read('target/roaming-frozen-after-commit.json');assert baseline['commit'].startswith('43a0cdb') and len(baseline['files'])==3539
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
old=assignments('tools/check_herding_runtime.py');old.update(assignments('tools/check_natural_runtime.py'));old['survivalcraft-bevy-natural-preview-v1.exe']='0992bc3079f0501acd3d76170fcc33aa63833c207a44546a02d53947139e975d';old['survivalcraft-bevy-roaming-preview-v1.exe']='4df3dc60aa4e94e08e1311141da7b386a1e57703990e8f2800084f9dbeb24e05';assert len(old)==16
binary=ROOT/'target/dev/debug/survivalcraft-bevy-escape-preview-v1.exe';binary_sha=sha(binary.read_bytes())
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest,name
raw=gzip.decompress((ROOT/'tests/fixtures/escape24/reference.json.gz').read_bytes());manifest=read('tests/fixtures/escape24/manifest.json');assert sha(raw)==manifest['sha256']=='3c7522d4918bfa94c4e3143579849b443649c3414275c7865a86c1239824dc99'
for folder in ['escape-reference-category-v2','escape-reference-category-v2-repeat']:assert (ROOT/'target'/folder/'reference.json').read_bytes()==raw
source=json.loads(raw);assert len(source['profiles'])==77 and {k:source[k]for k in ['profiles','wings']}==read('src/data/escape24.json');assert sum(not p['category_valid']for p in source['profiles'].values())==5
rea=read('validation/escape-rea-evidence.json');assert len(rea['methods'])==683 and not any(m['truncated']for m in rea['methods']);assert all(a['coverage']['state']=='complete'and not a['selection']['unmatched_type_names']for a in rea['artifacts'])
for name,count,key in [('scores',108,'cases'),('destinations',36,'cases'),('state',18000,'frames')]:
 r=read('validation/escape-'+name+'-source.json');assert r[key]==count and r['maximum_absolute_error']==0
assert read('validation/escape-state-source.json')['sound_requests']==21
runtime=read('validation/escape-authority-runtime.json');assert len(runtime)==4
for r in runtime:assert all(r[k]for k in ['bird_proximity_and_wing_alarm_chain','back_facing_bird_initially_calm_then_noise_only_alarm','normal_melee_injures_and_fish_flees','both_replicas_exact','pause_80_cycles_retains_rng_and_clock','actual_restart_retains_rng_ids_positions_and_resets_transients','all_resume_moving'])and r['save_version']==13 and not r['post_runtime_injection']
schema=read('validation/escape-save-schema.json');assert schema['corruptions_rejected']==6 and schema['legacy12_read'] and schema['library_and_load_headers_accept13']
for family in ['roaming','natural']:assert len(read('validation/escape-'+family+'-runtime.json'))==4
for mode in ['Survival','Creative']:
 r=read('validation/escape-server-'+mode+'.json');assert r['binary_sha256']==binary_sha and r['protocol']==40 and r['save_version']==13 and r['gameplay_server_processes']==2 and r['independent_tcp_clients']==2 and r['bootstrap_processes']==1
 initial=read('validation/escape-server-'+mode+'-initial.json');assert initial['binary_sha256']==binary_sha and initial['gameplay_server_processes']==2
 assert all(r[k]for k in ['normal_melee_fish_flees_and_bird_alarm_with_wings','two_replica_ids_identical','actual_restart_retains_component_random_ids_and_body_positions','only_random_serialized_for_escape_components','both_resume_autonomously']) and not r['post_runtime_injection']
tests=(ROOT/'target/escape-full-tests-final.log').read_text(encoding='utf8');assert '345 passed; 0 failed; 0 ignored' in tests and 'authority_level_clothes_jump_original_peaks_and_one_metre ... ok' in tests
clippy=(ROOT/'target/escape-clippy-final.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:'not in clippy
assert not (ROOT/'target/escape-fmt.log').read_text(encoding='utf8').strip()
kernel=(ROOT/'src/creature_escape.rs').read_text(encoding='utf8');assert all(word not in kernel for word in ['crate::authority','protocol::','WindowEvent','AssetServer','std::fs','Fluent'])
assert (ROOT/'assets/imported/Audio/Creatures/Wings/Wings1.wav').is_file()
report=dict(base=baseline['commit'],frozen_literal_files=len(baseline['files']),protected_old_aliases=len(old),protected_save_unchanged=True,protocol=40,max_save_version=13,profiles=77,original_zero_category_abstract_rejections=5,rea_methods=683,source_scores=108,source_destinations=36,source_state_frames=18000,source_sound_requests=21,source_maximum_absolute_error=0,authority_runtime_cases=4,actual_runtime_restarts=4,independent_gameplay_server_processes=4,bootstrap_processes=2,repeated_independent_gameplay_server_processes=4,total_independent_gameplay_server_processes=8,input_hitch_remaining=True,tests=345,strict_clippy_and_fmt=True,binary_sha256=binary_sha,native_pixel_parity_claimed=False,full_creature_ai_claimed=False)
(ROOT/'validation/escape-final-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))

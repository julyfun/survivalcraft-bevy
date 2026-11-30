"""Audit original execution, authoritative gameplay, native input and immutable history."""
import ast,gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/random-feed-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('e2b4ec3')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
def source(folder,dirs,digest):
 raw=gzip.decompress((ROOT/f'tests/fixtures/{folder}/reference.json.gz').read_bytes());assert sha(raw)==read(f'tests/fixtures/{folder}/manifest.json')['sha256']==digest
 for d in dirs:assert (ROOT/f'target/{d}/reference.json').read_bytes()==raw
 result=json.loads(raw);assert result['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71';return result
egg=source('eggs24',['eggs-reference-selector-final','eggs-reference-selector-repeat'],'2762faf00151bc14beb043d4025ae76feaa93de5b47367d8a7fd29a7b00ce849')
throw=source('throwable24',['throwable-reference-first','throwable-reference-repeat-actual'],'ffbde904416c36682fa34f192b7bbdc4048a24ecc20a2ba0f7e54b58a04e1f86')
bomb=source('bomb24',['bomb-reference-first','bomb-reference-repeat'],'6db36739a274f4f9dbdab8d7dd7371a50588992e945516b8d04a2be36d88f827')
assert egg['metadata']==read('src/data/eggs24.json') and len(egg['metadata']['types'])==50 and len(egg['metadata']['profiles'])==9
assert len(egg['hits'])==6000 and len(egg['selector'])==2016 and sum(len(t['frames']) for t in egg['traces'])==25920
assert len(throw['traces'])==572 and sum(len(t['frames']) for t in throw['traces'])==924 and len(read('src/data/throwables24.json'))==22
assert len(bomb['rows'])==120
assert read('validation/eggs-source-execution.json')==dict(bit_exact=True,frames=25920,laid=6648,loads=9)
impact=read('validation/eggs-impact-source-execution.json');assert impact['hits']==6000 and impact['spawned']==1600 and impact['laid_spawns']==600 and impact['random_exact']
t=read('validation/throwable-source-execution.json');assert t['frames']==924 and t['shots']==t['sounds']==264 and t['angular_random_pose_audio_exact'] and t['launch_maximum_absolute_error']==0
assert read('validation/bomb-source-execution.json')['source_registration_expiry_requests_exact']
rea=read('validation/eggs-rea-evidence.json');assert len(rea['methods'])==428 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
reports={name:read(f'validation/eggs-authority-{name}.json') for name in ['throw-reload','natural-cooking','cap','bomb','atomic-save','use-before-aim']}
assert {name:len(rows) for name,rows in reports.items()}=={'throw-reload':4,'natural-cooking':4,'cap':2,'bomb':4,'atomic-save':2,'use-before-aim':24}
assert all(not r['post_runtime_state_injection'] for rows in reports.values() for r in rows)
assert all(r['actual_runtime_restart'] and r['raw_projectile_hatched'] and r['cooked_and_ground_pickable_did_not_hatch'] and r['random_streams_preserved'] for r in reports['throw-reload'])
assert all(r['collected_laid_egg_cooked_in_real_furnace'] and r['returned_water_bucket'] and r['container_transfer_result']==9191542 and r['declared_bird_id']==1793469 for r in reports['natural-cooking'])
assert all(r['online_players']==2 and r['creatures']==43 and r['next_hatch_blocked_at_45'] and r['only_owner_receives_typed_notice'] for r in reports['cap'])
assert all(r['actual_runtime_restart'] and r['strict_five_second_fuse'] and r['both_peers_receive_real_explosion'] for r in reports['bomb'])
assert all(r['automatic_save_on_collision_frame'] and r['actual_runtime_restart'] and r['hatch_not_replayed'] for r in reports['atomic-save'])
assert all(r['ordinary_right_button_use_before_aim'] and r['held_mouse_does_not_throw_through_container'] and r['release_then_throw_after_closing'] for r in reports['use-before-aim'])
factory=read('validation/eggs-authority-factory-schema.json');assert factory['full_domain_factories']==50 and factory['counter_survives_entity_removal_and_reload'] and not factory['full_flying_swimming_humanoid_ai_claimed']
rf=read('validation/eggs-random-feed-regression.json');assert len(rf)==4 and all(r['natural_laid_eggs_independent'] and r['existing_food_and_inventory_unchanged'] for r in rf)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-eggs-preview-v1.exe';binary_sha=sha(binary.read_bytes())
old={}
for node in ast.parse((ROOT/'tools/check_herding_runtime.py').read_text(encoding='utf8')).body:
 if isinstance(node,ast.Assign):
  for target in node.targets:
   if isinstance(target,ast.Name) and target.id=='old':old.update(ast.literal_eval(node.value))
   elif isinstance(target,ast.Subscript) and isinstance(target.value,ast.Name) and target.value.id=='old':old[ast.literal_eval(target.slice)]=ast.literal_eval(node.value)
old['survivalcraft-bevy-herding-preview-v1.exe']='24772b3b81de4262843bbcab4f826b1572a5fa8582adbc1c24e4e9bfbf7743a4'
old['survivalcraft-bevy-eating-preview-v1.exe']='089ebd71aa9cf1d66fc6535480ce65dd5fb3732d61d3164ed3634d25eb89d372'
old['survivalcraft-bevy-random-feed-preview-v1.exe']='fbb0ea89bfaea46e44b5479693f1be27a91f66b1e2d9b106804f16d7571fc147'
old['survivalcraft-bevy-random-feed-preview-v2.exe']='82a948ab14e0b77ea44e8022ebc90b7a9774c7f6bd9361a91cab90556f9b6937'
assert len(old)==12
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest,name
cli=read('validation/eggs-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==7 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
 server=read(f'validation/eggs-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==39 and server['save_version']==10
 assert server['server_processes']==server['independent_tcp_clients']==2 and server['raw_throw_hatched'] and server['cooked_throw_did_not_hatch'] and server['actual_restart_preserved_randoms_and_counter'] and server['both_replicas_observed'] and not server['post_runtime_state_injection']
 for locale,dpi in [('en-US',1),('zh-CN',2)]:
  prefix=f'eggs-native-{mode}-{locale}-dpi{dpi}';native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json')
  assert check['binary_sha256']==binary_sha and check['states']==check['save_snapshot_barriers']==7
  assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed'] and not check['pixel_parity_claimed']
  assert check['raw_throw_hatched'] and check['natural_laying_and_walking_pickup'] and check['cooked_throw_did_not_hatch'] and check['renderer_ran']
  for row in native['states']:
   assert row['render']['ready'] and row['tick']>row['snapshot_after_save'];p=ROOT/'validation'/row['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n');images.append(dict(file=row['image'],sha256=sha(p.read_bytes())))
assert len(images)==28
assert '313 passed; 0 failed; 0 ignored' in (ROOT/'target/eggs-full-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/eggs-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
for file in ['lay_egg','eggs','throwable','bomb']:
 production=(ROOT/f'src/{file}.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
 assert all(w not in production for w in ['WindowEvent','KeyCode','Fluent','AssetServer','std::fs','Core','Runtime','tests/fixtures'])
assert 'retired: Vec<u64>' in (ROOT/'src/blast.rs').read_text(encoding='utf8')
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protected_old_aliases=len(old),protocol=39,max_save_version=10,binary_sha256=binary_sha,source_laying_frames=25920,source_laid_eggs=6648,source_impact_cases=6000,source_impact_spawns=1600,source_selector_cases=2016,source_throwing_frames=924,source_throws=264,source_bomb_boundaries=120,rea_methods=428,egg_types=50,ground_laying_templates=2,throwable_families=22,authority_cases=40,actual_runtime_restarts=10,random_feed_regression_cases=4,native_states=28,independent_server_processes=4,tests=313,atomic_retirement_is_authority_save_extension=True,images=images,whole_game_or_animal_system_complete=False)
(ROOT/'validation/eggs-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps({k:v for k,v in report.items() if k!='images'}))

"""Audit original weapon widgets, current native input and authority boundaries."""
import gzip,hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BASE='6ae890c';sha=lambda b:hashlib.sha256(b).hexdigest();read=lambda p:json.loads((ROOT/p).read_bytes())
rows=[r.split(b' ',1)for r in subprocess.check_output(['git','ls-tree','-r','--format=%(objectname) %(path)',BASE],cwd=ROOT).splitlines()];frozen=[r for r in rows if r[1].startswith((b'tests/fixtures/',b'src/data/',b'validation/'))]
actual=subprocess.check_output(['git','hash-object','--stdin-paths'],input=b'\n'.join(n for _,n in frozen)+b'\n',cwd=ROOT).splitlines();assert len(actual)==len(frozen)
for(expected,path),current in zip(frozen,actual):assert expected==current,path
for name in ['Cargo.toml','Cargo.lock','.cargo/config.toml','src/server.rs']:
    assert subprocess.check_output(['git','diff',BASE,'--',name],cwd=ROOT)==b'',name
m=read('tests/fixtures/weapon-editor24/manifest.json');raw=gzip.decompress((ROOT/'tests/fixtures/weapon-editor24/reference.json.gz').read_bytes());assert sha(raw)==m['sha256']=='a96a102aa77f4d10bb062cfabf64dbf39e2030eb8728422c5c10401b531f609b'
assert (m['layouts'],m['instructions'],m['positions'],m['rounds'],m['bars'],m['traces'],m['frames'],m['course_frames'])==(3,36,16,117,25,14,56,34)
for directory in ['target/weapon-editor-reference-final','target/weapon-editor-reference-repeat-final']:
    assert (ROOT/directory/'reference.json').read_bytes()==raw and read(directory+'/manifest.json')==m
w=read('tests/fixtures/weapon-editor-draw24/manifest.json');raw_draw=gzip.decompress((ROOT/'tests/fixtures/weapon-editor-draw24/reference.json.gz').read_bytes());packed=(ROOT/'src/data/weapon-editor-draw24.bin.gz').read_bytes()
assert sha(raw_draw)==w['reference_sha256']=='1d5da9f582fb7a31ca85ebf5283bf3d5a738ad1ee745615b180013f243723824'
assert sha(packed)==w['gzip_sha256']and sha(gzip.decompress(packed))==w['packed_sha256'];assert (w['draws'],w['captures'],w['geometries'],w['vertices'],w['indices'])==(178,1068,712,95536,245352)
for directory in ['target/weapon-editor-draw','target/weapon-editor-draw-repeat']:
    assert (ROOT/directory/'draws.json').read_bytes()==raw_draw
    assert sha((ROOT/directory/'initialization.json').read_bytes())==w['initialization_sha256']
assert (ROOT/'target/weapon-editor-packed-repeat.bin.gz').read_bytes()==packed
rea=read('validation/weapon-editor-rea-evidence.json');assert len(rea['methods'])==320 and all(not x['truncated']for x in rea['methods'])
assert all(a['coverage']['state']=='complete'and not a['selection']['unmatched_type_names']for a in rea['artifacts'])
assert {a['file']:a['sha256']for a in rea['artifacts']}=={k:v for k,v in w['assemblies'].items()if k in ['Engine.dll','Survivalcraft.exe']}
before=read('validation/weapon-editor-before-summary.json');assert sha((ROOT/'validation'/before['file']).read_bytes())==before['sha256']and not before['course_completed']and before['final_saved_crossbow_draw']==0
binary=ROOT/'target/dev/debug/survivalcraft-bevy-weapon-editor-preview.exe';binary_sha=sha(binary.read_bytes());checks=[]
for mode,locale,dpi in [('Survival','en-US',1),('Creative','en-US',1),('Survival','zh-CN',2),('Creative','zh-CN',2)]:
    stem=f'weapon-editor-native-{mode}-{locale}-dpi{dpi}';c=read('validation/'+stem+'-check.json');r=read('validation/'+stem+'.json')
    assert c['binary_sha256']==binary_sha and c['source_states']==17 and c['source_differences']==0
    assert c['ordered_save_snapshot_barriers']==17 and c['initial_crossbow_draw']==0 and c['pulling_and_no_outbound_drag_observed']
    assert c['no_stale_entity_commands']
    assert c['visible_preview_and_titles']and c['partial_full_loaded_views_change_and_release_resets']
    assert not c['post_runtime_inventory_or_core_writes']and not c['physical_input_claimed']
    assert len(c['images'])==11 and all('pulling'in s for s in r['states'])
    for im in c['images']:assert sha((ROOT/'validation'/im['file']).read_bytes())==im['sha256']
    checks.append(c)
authority=read('validation/weapon-editor-authority.json');assert len(authority)==4
for c in authority:
    assert c['partial_release_resets']and c['partial_close_preserves']and c['full_pull_then_actual_bolt_load']
    assert c['stale_or_unbegun_or_ready_or_out_of_range_rejected']and c['movement_clears_drag']and c['transient_drag_not_saved']and c['save_reload']
    assert c['active_modal_world_preserves_drag']
    assert not c['post_runtime_core_writes']
assert '208 passed; 0 failed; 0 ignored' in (ROOT/'target/weapon-editor-full-tests.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/weapon-editor-clippy.log').read_text(encoding='utf8')
language=read('validation/weapon-editor-i18n-assets.json');assert language['font_provenance_verified']and language['differences']==[]and all(c['missing_glyphs']==[]for c in language['locales'])
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';protected_sha=sha(protected.read_bytes());assert protected_sha=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report=dict(baseline=BASE,binary_sha256=binary_sha,protocol=35,maximum_save_format=7,full_tests=208,ignored=0,strict_clippy=True,
    original_widget_layouts=3,source_instructions=36,source_draw_positions=16,source_rounding_probes=117,source_pull_traces=14,source_pull_frames=56,source_wear_draws=25,
    custom_view_models=178,custom_projection_vertex_differences=0,repeat_exports_and_packs_identical=True,rea_methods=320,
    native_cases=4,native_source_states=68,native_images=44,ordered_save_snapshot_barriers=68,authority_cases=4,
    starts_unstrung=True,actual_partial_and_full_drag_then_bolt_loading=True,processing_only_target=True,transient_authority_gesture_not_saved=True,
    physical_input_claimed=False,source_framebuffer_parity_claimed=False,aiming_or_firing_implemented=False,
    historical_files_unchanged=len(frozen),protected_save_sha256=protected_sha,cargo_acceleration_and_transport_unchanged=True)
(ROOT/'validation/weapon-editor-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))

"""Audit original execution, native input, authority and frozen historical data."""
import gzip,hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
BASE='9741518'
sha=lambda b:hashlib.sha256(b).hexdigest()
read=lambda p:json.loads((ROOT/p).read_bytes())
rows=[row.split(b' ',1)for row in subprocess.check_output(['git','ls-tree','-r','--format=%(objectname) %(path)',BASE],cwd=ROOT).splitlines()]
frozen=[r for r in rows if r[1].startswith((b'tests/fixtures/',b'src/data/',b'validation/'))]
actual=subprocess.check_output(['git','hash-object','--stdin-paths'],input=b'\n'.join(n for _,n in frozen)+b'\n',cwd=ROOT).splitlines()
assert len(actual)==len(frozen)
for (expected,path),current in zip(frozen,actual):assert current==expected,path
for name in ['Cargo.toml','Cargo.lock','.cargo/config.toml','src/protocol.rs','src/server.rs','src/authority.rs']:
    assert subprocess.check_output(['git','diff',BASE,'--',name],cwd=ROOT)==b'',name
p=ROOT/'tests/fixtures/item-processing24';m=read('tests/fixtures/item-processing24/manifest.json');raw=gzip.decompress((p/'reference.json.gz').read_bytes())
assert sha(raw)==m['sha256']=='a9f00e6b47a73145139372aa07f86d6cb2c4581a1e9024160bddf77548020d06'
assert (m['probes'],m['calls'],m['cases'],m['frames'],m['edges'],m['course_frames'])==(2166,8664,34,98,4,12)
for directory in ['target/item-processing-reference-final','target/item-processing-reference-repeat-final']:
    assert (ROOT/directory/'reference.json').read_bytes()==raw
    assert (ROOT/directory/'reference.json.gz').read_bytes()==(p/'reference.json.gz').read_bytes()
    assert read(directory+'/manifest.json')==m
w=read('tests/fixtures/weapon-draw24/manifest.json');draw=gzip.decompress((ROOT/'tests/fixtures/weapon-draw24/reference.json.gz').read_bytes());packed=(ROOT/'src/data/weapon-draw24.bin.gz').read_bytes()
assert sha(draw)==w['reference_sha256']=='b3f6fe31684b69507c25a2e9bc42cb4cc46504b25a10d37d208f333bf28499fc'
assert sha(packed)==w['gzip_sha256'] and sha(gzip.decompress(packed))==w['packed_sha256']
assert (w['draws'],w['captures'],w['geometries'],w['vertices'],w['indices'])==(175,1050,700,93472,241236)
for directory in ['target/weapon-draw-reference','target/weapon-draw-reference-repeat']:
    assert (ROOT/directory/'draws.json').read_bytes()==draw
    assert sha((ROOT/directory/'initialization.json').read_bytes())==w['initialization_sha256']
assert (ROOT/'target/weapon-draw-packed-repeat.bin.gz').read_bytes()==packed
rea=read('validation/item-processing-rea-evidence.json')
assert len(rea['methods'])==180 and all(not x['truncated']for x in rea['methods'])
assert all(a['coverage']['state']=='complete'and not a['selection']['unmatched_type_names']for a in rea['artifacts'])
assert rea['artifacts'][0]['sha256']==w['assemblies']['Survivalcraft.exe']
language=read('validation/item-processing-i18n-assets.json')
assert language['font_provenance_verified']and language['differences']==[]
assert all(c['missing_glyphs']==[]for c in language['locales'])
assert read('assets/locales/manifest.json')['domains']['vitals']==dict(required=True,variables_must_match=True)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-item-processing-preview.exe';binary_sha=sha(binary.read_bytes())
checks=[]
for mode,locale,dpi in [('Survival','en-US',1),('Creative','en-US',1),('Survival','zh-CN',2),('Creative','zh-CN',2)]:
    stem=f'item-processing-native-{mode}-{locale}-dpi{dpi}'
    c=read('validation/'+stem+'-check.json')
    assert c['binary_sha256']==binary_sha and c['source_differences']==0 and c['source_states']==6
    assert c['ordered_save_snapshot_barriers']==7 and c['saved_slots_match_original']
    assert c['crossbow_initially_cocked_before_runtime']and not c['weapon_editor_or_aim_or_firing_claimed']
    assert not c['physical_input_claimed']and not c['post_runtime_inventory_or_core_writes']
    for im in c['images']:assert sha((ROOT/'validation'/im['file']).read_bytes())==im['sha256']
    checks.append(c)
authority=read('validation/item-processing-authority.json');assert len(authority)==4
for c in authority:
    assert (c['owned_load_steps'],c['stale_rejections'],c['shared_container_races'],c['each_race_successes'])==(5,5,3,1)
    assert c['save_reload']and not c['post_runtime_core_writes']
tests=(ROOT/'target/item-processing-full-tests.log').read_text(encoding='utf8')
assert '203 passed; 0 failed; 0 ignored' in tests
assert 'Finished' in (ROOT/'target/item-processing-clippy.log').read_text(encoding='utf8')
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
protected_sha=sha(protected.read_bytes());assert protected_sha=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report=dict(baseline=BASE,binary_sha256=binary_sha,protocol=34,maximum_save_format=7,full_tests=203,ignored=0,strict_clippy=True,
    source_capacity_probes=2166,source_processing_calls=8664,source_widget_cases=34,source_widget_frames=98,source_edge_cases=4,
    repeat_exports_identical=True,rea_methods=180,additional_weapon_models=175,source_draw_captures=1050,source_vertex_float_differences=0,
    native_cases=4,native_source_states=24,native_images=24,ordered_save_snapshot_barriers=28,authority_cases=4,shared_container_races=12,
    historical_files_unchanged=len(frozen),protected_save_sha256=protected_sha,physical_input_claimed=False,source_framebuffer_parity_claimed=False,
    crossbow_editor_or_aim_or_fire_implemented=False,original_invalid_add_exception_adapted_to_atomic_rejection=True,
    cargo_acceleration_protocol_save_schema_transport_and_authority_unchanged=True)
(ROOT/'validation/item-processing-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report,indent=2))

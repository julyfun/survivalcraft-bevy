"""Audit terrain entry readiness, authority boundaries and frozen evidence."""
import gzip,hashlib,json,subprocess
from pathlib import Path
from PIL import Image,ImageStat
from render_evidence import read_samples
ROOT=Path(__file__).resolve().parents[1]
BASE='e8c131a'
rows=[row.split(b' ',1) for row in subprocess.check_output(['git','ls-tree','-r','--format=%(objectname) %(path)',BASE],cwd=ROOT).splitlines()]
frozen=[r for r in rows if r[1].startswith((b'tests/fixtures/',b'src/data/',b'validation/'))]
hashes=subprocess.check_output(['git','hash-object','--stdin-paths'],input=b'\n'.join(n for _,n in frozen)+b'\n',cwd=ROOT).splitlines()
assert len(hashes)==len(frozen)
for (expected,name),actual in zip(frozen,hashes):assert expected==actual,name
allowed={'src/main.rs','src/render.rs','src/world_ready.rs','src/world_menu.rs','src/world_session.rs','src/stats_inventory_capture.rs','src/world_menu_capture.rs'}
changed=subprocess.check_output(['git','diff',BASE,'--name-only','--','src','Cargo.toml','Cargo.lock','.cargo'],cwd=ROOT).decode().splitlines()
assert set(changed)<=allowed,changed
manifest=json.loads((ROOT/'validation/entry-readiness-intermediate-manifest.json').read_bytes())
assert len(manifest['complete_intermediate_json_reports'])==6 and len(manifest['selected_pngs'])==2
for entry in manifest['complete_intermediate_json_reports']:
    data=(ROOT/'validation'/entry['file']).read_bytes()
    assert hashlib.sha256(data).hexdigest()==entry['gzip_sha256']
    assert hashlib.sha256(gzip.decompress(data)).hexdigest()==entry['decoded_sha256']
for entry in manifest['selected_pngs']:assert hashlib.sha256((ROOT/'validation'/entry['file']).read_bytes()).hexdigest()==entry['sha256']
before=json.loads((ROOT/'validation/entry-readiness-before-summary.json').read_bytes())
assert before['already_playing_when_terrain_pipeline_pending'] and before['first_visible_pipelines_ready_seconds']>before['cpu_ready_seconds']
assert not before['historical_three_sky_frames_exact_cause_proven']
checks=[];images=[];diagnostic_frames=0
for mode,locale,dpi in [('Survival','en-US',1),('Creative','en-US',1),('Survival','zh-CN',2),('Creative','zh-CN',2)]:
    stem=f'entry-readiness-native-{mode}-{locale}-dpi{dpi}'
    c=json.loads((ROOT/'validation'/f'{stem}-check.json').read_bytes())
    assert c['source_differences']==0 and c['source_frames']==15 and c['save_acknowledged']
    assert c['first_uncovered_frame_ready'] and c['terrain_visible_in_every_uncovered_screenshot'] and not c['playing_before_pipeline_ready']
    assert not c['physical_input_claimed'] and not c['post_runtime_core_inventory_or_camera_writes']
    assert c['ordered_save_and_subsequent_snapshot_barriers']==18
    raw_path=ROOT/'validation'/f'{stem}.json';samples=read_samples(json.loads(raw_path.read_bytes()),raw_path)
    assert len(samples)==c['render_readiness_samples']
    assert next(s for s in samples if s['playing'])['render']['ready']
    diagnostic_frames+=len(samples)
    checks.append(c);images+=c['images']
assert sum(c['material_ready_while_compute_pending_samples'] for c in checks)>0
material_only=json.loads((ROOT/'validation/entry-readiness-material-only-summary.json').read_bytes())
assert material_only['material_only_gate_insufficient'] and material_only['ground_pixel_check_failed']
with Image.open(ROOT/'validation'/material_only['failed_first_play']['file']) as im:
    roi=im.convert('RGB').crop((30,666,180,710));mean=ImageStat.Stat(roi).mean
    assert mean[0]-mean[2]<0 and len(roi.getcolors(1_000_000)or[])==1
menus=[]
for locale in ['en-US','zh-CN']:
    c=json.loads((ROOT/'validation'/f'entry-world-menu-native-{locale}-check.json').read_bytes())
    assert [e['world'] for e in c['entries']]==['Menu Alpha','Menu Alpha','Menu Beta'] and not c['stale_world_acknowledgement_used']
    assert all(e['render']['ready'] for e in c['entries']) and len({e['render']['epoch'] for e in c['entries']})==3
    raw_path=ROOT/'validation'/f'entry-world-menu-native-{locale}.json';samples=read_samples(json.loads(raw_path.read_bytes()),raw_path)
    assert len(samples)==c['render_readiness_samples']
    diagnostic_frames+=len(samples)
    menus.append(c);images+=c['images']
sha=hashlib.sha256((ROOT/'target/dev/debug/survivalcraft-bevy-world-ready-preview.exe').read_bytes()).hexdigest()
assert all(c['binary_sha256']==sha for c in checks+menus)
for i in images:assert hashlib.sha256((ROOT/'validation'/i['file']).read_bytes()).hexdigest()==i['sha256']
old=json.loads((ROOT/'validation/stats-inventory-native-Survival-zh-CN-dpi2.json').read_bytes());pixels=[]
for e in old['images'][:4]:
    with Image.open(ROOT/'validation'/e['file']) as im:
        roi=im.convert('RGB').crop((30,666,180,710));mean=ImageStat.Stat(roi).mean
        pixels.append(dict(stage=e['stage'],red_minus_blue=mean[0]-mean[2],colors=len(roi.getcolors(1_000_000)or[])))
assert all(p['red_minus_blue']<0 and p['colors']==1 for p in pixels[:3])
assert pixels[3]['red_minus_blue']>10 and pixels[3]['colors']>50
assert '196 passed; 0 failed; 0 ignored' in (ROOT/'target/entry-readiness-full-tests.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/entry-readiness-clippy.log').read_text(encoding='utf8')
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
protected_sha=hashlib.sha256(protected.read_bytes()).hexdigest()
assert protected_sha=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report=dict(baseline=BASE,binary_sha256=sha,protocol=34,maximum_save_format=7,server_transport_input_dependencies_and_dev_acceleration_unchanged=True,
    historical_files_unchanged=len(frozen),protected_save_sha256=protected_sha,full_tests=196,ignored=0,strict_clippy=True,
    direct_native_cases=len(checks),menu_native_cases=len(menus),source_inventory_frames=60,world_entries=6,after_images=len(images),
    baseline_cpu_ready_seconds=before['cpu_ready_seconds'],baseline_visible_pipelines_ready_seconds=before['first_visible_pipelines_ready_seconds'],
    historical_sky_frames_rejected_by_pixel_gate=pixels[:3],first_recovered_historical_frame=pixels[3],
    first_view_terrain_ready=True,material_ready_compute_still_pending_frames=sum(c['material_ready_while_compute_pending_samples'] for c in checks),
    ordered_save_snapshot_barriers=72,material_only_negative_control_reproduced=True,old_world_acknowledgement_used=False,physical_input_claimed=False,source_framebuffer_parity_claimed=False,
    full_original_spawn_wait_state_machine_implemented=False,private_worlds_only=True,complete_intermediate_reports_compressed=6,selected_control_pngs=2,lossless_final_diagnostic_frames=diagnostic_frames)
(ROOT/'validation/entry-readiness-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report,indent=2))

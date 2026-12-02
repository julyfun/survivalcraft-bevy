"""Private native movement, sharp UI atlases and weather across modal screens."""
import argparse,hashlib,json,os,shutil,subprocess,time
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True)
a=p.parse_args();exe=a.binary.resolve();directory=a.save_dir.resolve()
assert directory.is_relative_to(ROOT/'target') and not directory.exists();directory.mkdir(parents=True)
sha=hashlib.sha256(exe.read_bytes()).hexdigest();env=os.environ.copy();env.setdefault('WGPU_BACKEND','dx12')
env['PATH']=os.pathsep.join([str(exe.parent/'deps'),subprocess.check_output(['rustc','--print','target-libdir'],text=True).strip(),env['PATH']])
cases=[]
for locale,dpi in [('zh-CN',1),('en-US',2)]:
 case=directory/f'{locale}-dpi{dpi}';case.mkdir();started=time.time_ns()
 with (case/'run.log').open('wb') as log:
  process=subprocess.Popen([str(exe),'--capture-motion-feedback','--locale',locale,'--capture-hotbar-dpi',str(dpi),'--save-dir',str(case/'world')],cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
  try:
   deadline=time.monotonic()+240
   while process.poll() is None:
    assert b'panicked at' not in (case/'run.log').read_bytes(),f'Native panic: {case / "run.log"}'
    if time.monotonic()>deadline:raise subprocess.TimeoutExpired(process.args,240)
    time.sleep(.1)
   if process.returncode:raise subprocess.CalledProcessError(process.returncode,process.args)
  finally:
   if process.poll() is None:process.kill();process.wait(timeout=5)
 report=ROOT/'validation/motion-icons-rain.json';assert report.stat().st_mtime_ns>=started
 r=json.loads(report.read_bytes());assert r['saved'] and r['ordinary_input_and_save']
 assert not r['post_runtime_core_session_camera_injection'] and not r['physical_input_claimed']
 assert r['sub_tick_moving_pairs']>=3 and len(r['motion_frames'])>=10
 assert len(r['bob_offsets'])==len(r['motion_frames']) and max(r['bob_offsets'])-min(r['bob_offsets'])>.02
 assert [x['stage'] for x in r['records']]==['playing','pause','chest']
 for row in r['records']:
  assert row['rain_vertices']>=10 and row['source_mips']==1 and row['terrain_mips']==5
  assert row['icon_sizes']==[[9,192,192],[29,192,192]]
  path=ROOT/row['image'];assert path.stat().st_mtime_ns>=started
  with Image.open(path) as im:assert im.size==(1180,720)
  shutil.copy2(path,case/path.name)
 assert r['records'][0]['playing'] and not r['records'][1]['playing'] and r['records'][2]['chest']
 shutil.copy2(report,case/report.name)
 frames=r['motion_frames'];seconds=frames[-1][0]-frames[0][0]
 cases.append(dict(locale=locale,dpi=dpi,camera_samples=len(frames),sub_tick_moving_pairs=r['sub_tick_moving_pairs'],camera_sampling_hz=(len(frames)-1)/seconds,icons_192=True,separate_ui_and_world_atlases=True,pause_and_chest_rain_visible=True))
 print(cases[-1],flush=True)
assert hashlib.sha256(exe.read_bytes()).hexdigest()==sha
(directory/'report.json').write_text(json.dumps(dict(binary_sha256=sha,cases=cases,scope='Live local authoritative runtime; synthetic app inputs, no physical-input claim or original-framebuffer comparison.'),indent=2)+'\n',encoding='utf8')

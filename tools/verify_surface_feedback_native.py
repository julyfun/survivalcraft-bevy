"""Private GPU acceptance for lit entry, liquid animation, color, fresh drops and tool chests."""
import argparse, hashlib, json, os, shutil, subprocess, time
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True)
a=p.parse_args();exe=a.binary.resolve();output=a.save_dir.resolve()
assert output.is_relative_to(ROOT/'target') and not output.exists();output.mkdir(parents=True)
sha=hashlib.sha256(exe.read_bytes()).hexdigest();env=os.environ.copy();env.setdefault('WGPU_BACKEND','dx12')
env['PATH']=os.pathsep.join([str(exe.parent/'deps'),subprocess.check_output(['rustc','--print','target-libdir'],text=True).strip(),env['PATH']])
runs=[]
for locale,dpi in [('zh-CN',1),('en-US',2)]:
 case=output/f'{locale}-dpi{dpi}';case.mkdir();started=time.time_ns();log_path=case/'run.log'
 with log_path.open('wb') as log:
  proc=subprocess.Popen([str(exe),'--capture-surface-feedback','--locale',locale,'--capture-hotbar-dpi',str(dpi),'--save-dir',str(case/'world')],cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
  try:
   deadline=time.monotonic()+200
   while proc.poll() is None:
    assert b'panicked at' not in log_path.read_bytes(),f'Native panic: {log_path}'
    if time.monotonic()>deadline:raise subprocess.TimeoutExpired(proc.args,200)
    time.sleep(.1)
   assert proc.returncode==0,f'Native exit {proc.returncode}: {log_path}'
  finally:
   if proc.poll() is None:proc.kill();proc.wait(timeout=5)
 report=ROOT/'validation/surface-feedback.json';assert report.stat().st_mtime_ns>=started
 r=json.loads(report.read_bytes());assert r['saved'] and r['ordinary_inputs'] and not r['post_runtime_state_injection']
 assert [e['stage'] for e in r['records']]==['loading','entry','liquid-a','liquid-b','drop','tools','ivy-side']
 rows={e['stage']:e for e in r['records']}
 for row in r['records']:
  path=ROOT/row['image'];assert path.stat().st_mtime_ns>=started
  with Image.open(path) as im:assert im.size==(1180,720)
  shutil.copy2(path,case/path.name)
  assert row['captions']==0
  assert all(c['font']==24 and not c['shadow'] for c in row['counts'])
 entry=rows['entry']['render'];assert entry['ready'] and entry['light_chunks']==entry['required_light_chunks']==49
 frames=r['loading_frames'];assert any(not f['playing'] and f['render']['light_chunks']<49 for f in frames)
 assert next(f for f in frames if f['playing'])['render']['ready']
 with Image.open(case/'surface-feedback-entry.png') as original:
  colors=list(original.convert('RGB').crop((50,400,1100,600)).getdata())
  assert sum(max(c)>35 for c in colors)>len(colors)*.6,'First uncovered view was black'
 first,second=rows['liquid-a'],rows['liquid-b']
 assert first['atlas']['source_hash']==second['atlas']['source_hash']
 assert first['atlas']['water']!=second['atlas']['water'] and first['atlas']['magma']!=second['atlas']['magma']
 assert first['atlas']['mips']==second['atlas']['mips']==5
 with Image.open(case/'surface-feedback-liquid-a.png') as ia,Image.open(case/'surface-feedback-liquid-b.png') as ib:
  ia,ib=ia.convert('RGB'),ib.convert('RGB')
  for name in ['water','magma']:
   x,y=map(round,first['points'][name]);box=(x-9,y-9,x+10,y+10)
   aa=list(ia.crop(box).getdata());bb=list(ib.crop(box).getdata())
   assert sum(a!=b for a,b in zip(aa,bb))>10,f'{name} had no visible animation'
  for name in ['ivy','wild-rye','lamp']:
   x,y=map(round,first['points'][name]);pixels=list(ia.crop((x-16,y-16,x+17,y+17)).getdata())
   if name=='lamp':matched=sum(r>g*1.35 and g>b*1.1 and r>30 for r,g,b in pixels)
   else:matched=sum(g>r*1.08 and g>b*1.08 and g>30 for r,g,b in pixels)
   assert matched>=3,f'{name} lost its original tint'
 drops=r['drop_frames'];assert len(drops)>=8
 assert all(d['max_rgb']>100 for d in drops),'Freshly mined drop flashed black'
 expected={113,114,115,36,37,38,165,218,222}
 chest={s['value']&1023 for s in rows['tools']['chest'] if s['count']}
 assert expected<=chest
 icons={i['value']&1023 for i in rows['tools']['tool_icons'] if i['width']==i['height']==192};assert expected<=icons
 assert any(c['value']=='40' for c in rows['tools']['counts'])
 assert rows['ivy-side']['camera'][0]<-4
 shutil.copy2(report,case/report.name)
 runs.append(dict(locale=locale,dpi=dpi,screenshots=7,entry_light_chunks=49,fresh_drop_frames=len(drops),all_nine_digging_tools=True,source_count_shadow=False,animated_water_and_magma=True,ivy_side_view=True))
 print(runs[-1],flush=True)
assert hashlib.sha256(exe.read_bytes()).hexdigest()==sha
(output/'report.json').write_text(json.dumps(dict(binary_sha256=sha,manifest_sha256=hashlib.sha256((ROOT/'assets/config/debug-starter-chests.json').read_bytes()).hexdigest(),cases=runs,post_runtime_state_injection=False,physical_input_claimed=False),indent=2)+'\n',encoding='utf8')

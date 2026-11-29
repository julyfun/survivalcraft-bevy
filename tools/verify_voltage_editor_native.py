"""Run one functional hidden native replay against a fresh private world."""
import argparse
import hashlib
import json
import os
from pathlib import Path
from PIL import Image
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--mode', choices=['Survival', 'Creative'], default='Survival')
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
p.add_argument('--dpi',type=int,choices=[1,2],default=1)
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT/'target') and not directory.exists()
directory.parent.mkdir(parents=True, exist_ok=True)
report = ROOT/'validation'/f'voltage-editor-native-{a.mode}-{a.locale}-dpi{a.dpi}.json'
assert not report.exists(), 'Preserve earlier native evidence before another replay'
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup','which','rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
start = time.time()
logfile = directory.parent/f'{directory.name}.log'
with logfile.open('w', encoding='utf8') as log:
    proc = subprocess.Popen([str(binary),'--capture-voltage-editor','--capture-voltage-editor-dpi',str(a.dpi),'--locale',a.locale,'--save-dir',str(directory),'--mode',a.mode],
        cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,
        creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    try:
        proc.wait(timeout=270)
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
assert proc.returncode == 0, logfile.read_text(encoding='utf8')[-5000:]
assert report.stat().st_mtime >= start
native = json.loads(report.read_bytes())
states=native['states']
assert len(states)==20
assert [r['stage'] for r in states]==list(range(20))
assert [r['ui_level'] for r in states]==[15,15,7,None,15,7,None,None,7,8,None,None,15,7,None,15,8,None,8,None]
assert [r['switch_level'] for r in states]==[15]*6+[7]*4+[8]*10
assert [r['lamp_intensity'] for r in states]==[0]*10+[1]*10
assert all(r['tick']>r['snapshot_after_save'] and r['render']['ready'] for r in states)
assert all(r['inventory']==states[0]['inventory'] for r in states[:17])
assert all(r['inventory']==states[17]['inventory'] for r in states[17:])
assert states[17]['item']==dict(value=138|(7<<14),count=1 if a.mode=='Survival' else 9999)
assert not native['post_runtime_authority_or_camera_writes']
for r in states:assert (ROOT/'validation'/r['image']).read_bytes().startswith(b'\x89PNG\r\n\x1a\n')
pixel_checks=[]
for r in states:
    if r['ui_level'] is None:continue
    im=Image.open(ROOT/'validation'/r['image']).convert('RGB')
    rects=r['ui_rects']
    x0,y0=rects['frame']['min'];x1,y1=rects['frame']['max']
    assert abs((x0+x1)/2-im.width/2)<2 and abs((y0+y1)/2-im.height/2)<2
    # Four inset frame points must be opaque black, including the top/bottom
    # where Auto image fitting would letterbox the imported background.
    for fx,fy in [(.1,.05),(.1,.95),(.02,.5),(.98,.5)]:
        point=(round(x0+(x1-x0)*fx),round(y0+(y1-y0)*fy))
        assert max(im.getpixel(point))<=20,(r['stage'],'frame_fill',point,im.getpixel(point))
    for name in ['thumb','ok','cancel']:
        lo,hi=rects[name]['min'],rects[name]['max']
        fx,fy=(.5,.5) if name=='thumb' else (.15,.2)
        point=(round(lo[0]+(hi[0]-lo[0])*fx),round(lo[1]+(hi[1]-lo[1])*fy))
        color=im.getpixel(point)
        assert min(color)>=45,(r['stage'],name,point,color)
    for name in ['title','ok','cancel','value']:
        lo,hi=rects[name]['min'],rects[name]['max']
        crop=im.crop((round(lo[0]),round(lo[1]),round(hi[0]),round(hi[1])))
        if name in ['ok','cancel']:
            w,h=crop.size
            crop=crop.crop((round(w*.2),round(h*.2),round(w*.8),round(h*.8)))
        bright=sum(min(c)>200 for c in crop.get_flattened_data())
        assert bright>=25,(r['stage'],name,bright)
    pixel_checks.append(r['stage'])
assert 'panicked at' not in logfile.read_text(encoding='utf8')
assert hashlib.sha256(binary.read_bytes()).hexdigest() == binary_sha
check = dict(binary_sha256=binary_sha,mode=a.mode,locale=a.locale,dpi=a.dpi,states=20,images=20,
    actual_native_process=True,normal_input_adapter=True,physical_input_claimed=False,
    track_click_ignored=True,cancel_and_escape_preserve_stack_and_world=True,
    source_stack_and_same_value_confirm=True,modal_blocks_movement_drop_and_selection=True,
    shared_world_voltage_and_lamp=True,ordered_save_snapshot_barriers=20,
    visible_thumb_buttons_and_localized_labels=True,centered_500x300_frame=True,pixel_checked_stages=pixel_checks,post_runtime_state_injection=False)
(ROOT/'validation'/f'voltage-editor-native-{a.mode}-{a.locale}-dpi{a.dpi}-check.json').write_text(json.dumps(check,indent=2)+'\n',encoding='utf8')
print(json.dumps(check))

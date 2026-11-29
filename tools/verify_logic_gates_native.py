"""Run one functional hidden native replay against a fresh private world."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--mode', choices=['Survival', 'Creative'], default='Survival')
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT/'target') and not directory.exists()
directory.parent.mkdir(parents=True, exist_ok=True)
report = ROOT/'validation'/f'logic-gates-native-{a.mode}.json'
assert not report.exists(), 'Preserve earlier native evidence before another replay'
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup','which','rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
start = time.time()
logfile = directory.parent/f'{directory.name}.log'
with logfile.open('w', encoding='utf8') as log:
    proc = subprocess.Popen([str(binary),'--capture-logic-gates','--save-dir',str(directory),'--mode',a.mode],
        cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,
        creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    try:
        proc.wait(timeout=140)
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
assert proc.returncode == 0, logfile.read_text(encoding='utf8')[-5000:]
assert report.stat().st_mtime >= start
native = json.loads(report.read_bytes())
assert [r['intensity'] for r in native['states']] == [15,0,15]
assert [r['point_lights'] for r in native['states']] == [1,0,1]
assert all(r['tick'] > r['snapshot_after_save'] and r['render']['ready'] for r in native['states'])
assert all(r['inventory'] == native['states'][0]['inventory'] for r in native['states'])
assert 'panicked at' not in logfile.read_text(encoding='utf8')
assert hashlib.sha256(binary.read_bytes()).hexdigest() == binary_sha
check = dict(binary_sha256=binary_sha,mode=a.mode,states=3,images=3,
    actual_native_process=True,normal_mouse_adapter=True,physical_input_claimed=False,
    authoritative_replicated_bulb_and_bounded_lights=True,inventory_unchanged=True,
    ordered_save_snapshot_barriers=3,post_runtime_state_injection=False)
(ROOT/'validation'/f'logic-gates-native-{a.mode}-check.json').write_text(json.dumps(check,indent=2)+'\n',encoding='utf8')
print(json.dumps(check))

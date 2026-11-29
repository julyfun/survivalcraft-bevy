"""Independent server processes under actual Windows destination-file sharing conflicts."""
import argparse,hashlib,json,os,re,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from windows_share_lock import DenyRename,ReadOnly
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--old-binary',type=Path,required=True)
p.add_argument('--save-dir',type=Path,required=True)
p.add_argument('--baseline-only',action='store_true')
a=p.parse_args();binary=a.binary.resolve();old=a.old_binary.resolve();directory=a.save_dir.resolve()
assert not directory.exists() and ROOT/'target' in directory.parents and os.name=='nt'
directory.mkdir(parents=True)
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip());env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
old_sha=hashlib.sha256(old.read_bytes()).hexdigest();assert old_sha=='794ea4642619001cee21a79ecb08720d332e5aadbb28d639c10f37699670e328'

def run_case(executable,label,hold,expect_failure,load=None,readonly=False):
    private=directory/label;log=directory/f'{label}.log';peers=[]
    args=['--load-save',str(load)] if load else ['--stats-inventory-course','--save-dir',str(private)]
    with log.open('w',encoding='utf8') as stream:
        proc=subprocess.Popen([str(executable),'--server','127.0.0.1:0','--server-ticks','100',*args],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            deadline=time.monotonic()+12;address=None
            while time.monotonic()<deadline:
                match=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',log.read_text(encoding='utf8',errors='replace'))
                if match:address=('127.0.0.1',int(match[1]));break
                assert proc.poll() is None;time.sleep(.01)
            assert address
            save=load or next(private.glob('*.server.json'));stored=json.loads(save.read_bytes());token=stored['players'][str(stored['local_owner'])]['token']
            owner=Peer(address,token);peers.append(owner);observer=Peer(address);peers.append(observer);wait(peers,lambda:all(peer.welcome for peer in peers))
            ready=[peer.input(active=False) for peer in peers]
            wait(peers,lambda:all(peer.results.get(sequence) is True and peer.snapshots for peer,sequence in zip(peers,ready)))
            # Drain a completed ordinary save before introducing the real OS lock.
            flush_sequence=owner.command('Save')
            wait(peers,lambda:owner.results.get(flush_sequence) is True and any(s['you']['acknowledged']>=flush_sequence and any(t>=s['tick'] for t in owner.saved_ticks) for s in owner.snapshots))
            owner.saved_ticks.clear();owner.saved=False
            before=save.read_bytes();began=time.monotonic();error=None
            with (ReadOnly(save) if readonly else DenyRename(save)) as blocker:
                owner.input(axes=(.25,0,0),active=True)
                sequence=owner.command('Save')
                while time.monotonic()-began<hold:
                    for peer in peers:
                        try:peer.read()
                        except AssertionError as e:
                            if 'Server save failed:' not in str(e):raise
                            error=str(e)
                    assert save.read_bytes()==before,'A blocked replace changed the old snapshot'
                    if readonly:assert blocker.readonly(),'Save changed the readonly attribute'
                    if not expect_failure:assert error is None and not owner.saved_ticks
                    time.sleep(.002)
            if expect_failure:
                assert error and 'os error' in error,error
                if readonly:assert 'after 1 attempt(s)' in error,error
            else:wait(peers,lambda:owner.saved and owner.results.get(sequence) is True)
            after=json.loads(save.read_bytes());assert after['players'][str(stored['local_owner'])]['view']['inventory']==stored['players'][str(stored['local_owner'])]['view']['inventory']
            for peer in peers:
                try:peer.close()
                except OSError:pass
            peers.clear();code=proc.wait(timeout=10);assert (code!=0)==expect_failure,(label,code,log.read_text(encoding='utf8',errors='replace'))
            return dict(label=label,hold_ms=round(hold*1000),two_tcp_clients=True,old_bytes_unchanged_while_locked=True,readonly_attribute_preserved=readonly,expected_failure=expect_failure,observed_error=error,exit_code=code,save=str(save.relative_to(ROOT)),inventory_preserved=True)
        finally:
            for peer in peers:
                try:peer.socket.close()
                except OSError:pass
            if proc.poll() is None:proc.terminate();proc.wait(timeout=5)

baseline=run_case(old,'baseline',.15,True)
if a.baseline_only:
    (directory/'baseline.json').write_text(json.dumps(baseline,indent=2)+'\n',encoding='utf8');print(json.dumps(baseline));raise SystemExit
cases=[run_case(binary,'transient-short',.08,False),run_case(binary,'transient-long',.22,False),run_case(binary,'permanent',.7,True),run_case(binary,'readonly',.1,True,readonly=True)]
# The same prior program reads the new serialized format after leases release.
save=ROOT/cases[1]['save'];reader_log=directory/'prior-reader.log'
with reader_log.open('w',encoding='utf8') as stream:
    subprocess.run([str(old),'--server','127.0.0.1:0','--server-ticks','1','--load-save',str(save)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,check=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
assert isinstance(json.loads(save.read_bytes())['players'],dict)
result=dict(protocol=34,binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),baseline_binary_sha256=old_sha,baseline=baseline,cases=cases,current_processes=4,baseline_processes=1,prior_reader_processes=1,no_post_runtime_state_injection=True)
(ROOT/'validation/atomic-save-server-report.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(result,indent=2))

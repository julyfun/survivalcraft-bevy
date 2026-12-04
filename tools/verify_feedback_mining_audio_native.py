"""Private ordinary mining; audit every actual AudioSink and original PCM payload."""
import argparse,hashlib,json,os,shutil,struct,subprocess,time,wave
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True)
a=p.parse_args();exe=a.binary.resolve();directory=a.save_dir.resolve()
assert directory.is_relative_to(ROOT/'target') and not directory.exists();directory.mkdir(parents=True)
digest=hashlib.sha256(exe.read_bytes()).hexdigest();env=os.environ.copy();env.setdefault('WGPU_BACKEND','dx12')
env['PATH']=os.pathsep.join([str(exe.parent/'deps'),subprocess.check_output(['rustc','--print','target-libdir'],text=True).strip(),env['PATH']])
catalog={r['file']:r for r in json.loads((ROOT/'assets/imported/catalog.json').read_bytes())};cases=[]
for name,block in [('wood',9),('birch',10),('spruce',11),('mimosa',255),('poplar',262),('planks',21),('dirt',2)]:
    case=directory/name;case.mkdir();started=time.time_ns()
    with (case/'run.log').open('wb') as log:
        subprocess.run([str(exe),'--capture-mining-audio',name,'--save-dir',str(case/'world')],cwd=ROOT,env=env,
            stdout=log,stderr=subprocess.STDOUT,check=True,timeout=90,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    path=ROOT/f'validation/feedback-mining-audio-{block}.json';assert path.stat().st_mtime_ns>=started
    r=json.loads(path.read_bytes());assert r['save_acknowledged'] and r['default_sound_volume']==.5
    assert not r['post_runtime_core_session_camera_or_sound_injection'] and not r['physical_input_claimed']
    family='Dirt' if block==2 else 'Wood';prefix=f'imported/Audio/Impacts/{family}/'
    sounds=[s for s in r['final']['recent'] if s['id']>=r['first_material_id']]
    assert sounds and r['final']['pending']==r['final']['dropped']==r['final']['active_sinks']==0
    assert all(s['path'].startswith(prefix) for s in sounds),sounds
    # Fire/rain loops exist normally even without a source. Observe their peak
    # over the whole course and require silence; do not mute them for the test.
    silent=[s for s in r['actual_sinks'] if not s['path'].startswith(prefix)]
    # Ignore device gain roundoff far below one step of the source 16-bit PCM.
    assert all(s['path'] in ('imported/Audio/Fire.wav','imported/Audio/Rain.wav') and 0 <= s['volume'] <= 2**-40 for s in silent),silent
    audible=[s for s in r['actual_sinks'] if s['path'].startswith(prefix)]
    assert audible
    assert all(s['volume'] in (.25,.5) and .5<=s['speed']<=2 for s in audible)
    assert any(s['volume']==.5 for s in audible),'Completed break sound not observed'
    for sound in audible:
        wav=ROOT/'assets'/sound['path'];rel=wav.relative_to(ROOT/'assets/imported').as_posix()
        with wave.open(str(wav),'rb') as w:
            assert w.getsampwidth()==2;pcm=w.readframes(w.getnframes())
            payload=b'\0\0'+struct.pack('<iii',w.getnchannels(),w.getframerate(),len(pcm))+pcm
        assert hashlib.sha256(payload).hexdigest()==catalog[rel]['sha256']
    shutil.copy2(path,case/path.name);image=ROOT/f'validation/feedback-mining-audio-{block}.png'
    assert image.stat().st_mtime_ns>=started;shutil.copy2(image,case/image.name)
    cases.append(dict(block=block,case=name,actual_sinks=len(r['actual_sinks']),audible_sinks=len(audible),silent_loops=len(silent),material_events=len(sounds),
        no_unexpected_audio_sources=True,source_pcm_matches=True,default_gain=.5,save_acknowledged=True))
    print(cases[-1],flush=True)
assert hashlib.sha256(exe.read_bytes()).hexdigest()==digest
(directory/'report.json').write_text(json.dumps(dict(binary_sha256=digest,cases=cases,scope='Stationary mining in private scenes; actual device sinks, no speaker recording.'),indent=2)+'\n',encoding='utf8')

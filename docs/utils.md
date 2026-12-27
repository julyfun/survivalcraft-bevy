show crates dep graph:
```
python -c "import pathlib,subprocess,webbrowser;p=pathlib.Path('target/crates-meta.js');p.parent.mkdir(exist_ok=True);p.write_bytes(b'window.META='+subprocess.check_output(['cargo','metadata','--format-version=1','--no-deps']));webbrowser.open(pathlib.Path('docs/crates.html').resolve().as_uri())"
```

run dev:
```
$env:PATH = "$PWD\target\dev\debug\deps;$(rustc --print target-libdir);$env:PATH"
.\target\dev\debug\survivalcraft-bevy.exe
```

"""Decode the original embedded DebugFont, preserving pixels and glyph metrics."""
import argparse, itertools, json, shutil
from pathlib import Path
from PIL import Image
from import_font import export

def build(source: Path, output: Path, scratch: Path):
    scratch.mkdir(parents=True, exist_ok=True)
    binary = scratch / 'DebugFont.bin'
    shutil.copyfile(source, binary)
    font = export(binary)
    alpha = Image.open(binary.with_suffix('.png')).getchannel('A').tobytes()
    runs = [[len(list(group)), value] for value, group in itertools.groupby(alpha)]
    output.write_text(json.dumps([dict(size=0, font=font, alpha_rle=runs)], separators=(',', ':')), encoding='utf8')
    print('Original DebugFont:', font['height'], 'px;', output.stat().st_size, 'runtime bytes')

if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--source',type=Path,default=Path('reference/Engine/Engine.Resources.Embedded.DebugFont.dat'))
    p.add_argument('--output',type=Path,default=Path('src/data/debug-font24.json'))
    p.add_argument('--scratch',type=Path,default=Path('target/debug-font-reference'))
    args=p.parse_args();build(args.source,args.output,args.scratch)

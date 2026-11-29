"""Import the original underlined vital stats font without rewriting historical fonts."""
import argparse
import itertools
import json
from pathlib import Path
from PIL import Image
from import_font import export

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--check', action='store_true')
a = p.parse_args()
faces = []
for size in ('18u',):
    source = ROOT / f'assets/imported/Fonts/Pericles{size}.bin'
    metadata = export(source)
    with Image.open(source.with_suffix('.png')) as image:
        alpha = image.convert('RGBA').getchannel('A').tobytes()
    rle = [[sum(1 for _ in group), value] for value, group in itertools.groupby(alpha)]
    faces.append(dict(size=18, underlined=True, font=metadata, alpha_rle=rle))
data = json.dumps(faces, ensure_ascii=False, separators=(',', ':')).encode('utf8')
path = ROOT / 'src/data/vital-stats-fonts24.json'
if a.check:
    assert path.read_bytes() == data, 'Original underlined font import changed'
else:
    path.write_bytes(data)
print(json.dumps(dict(fonts=len(faces), matches=True)))

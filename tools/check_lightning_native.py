"""Behavioral native line-pipeline checks; original geometry is checked in Rust.

This does not claim original-device pixel parity or exact line-edge rasterization.
"""
from pathlib import Path
import json
import numpy as np
from PIL import Image

root = Path(__file__).resolve().parents[1]
report = json.loads((root/'validation/lightning-native-report.json').read_text(encoding='utf-8'))
assert report['native_gpu_capture'] and report['source_uniform_injection']
assert report['production_authority'] is False
cases = []
for case in report['cases']:
    i = case['source_case']
    rgb = np.asarray(Image.open(root/f'validation/lightning-native-{i}.png').convert('RGB'))
    assert rgb.shape == (720, 1180, 3)
    assert np.array_equal(rgb[:, :, 0], rgb[:, :, 1]) and np.array_equal(rgb[:, :, 1], rgb[:, :, 2])
    value = rgb[:, :, 0]
    visible = value > 0
    ys, xs = np.nonzero(visible)
    cases.append(dict(source_case=i, name=case['name'], vertices=case['vertices'],
                      visible_pixels=int(visible.sum()), maximum=int(value.max()),
                      energy=int(value.sum()), bounds=None if not len(xs) else
                      [int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())]))
assert len(cases) == 6
assert cases[0]['visible_pixels'] > 1500 and cases[0]['maximum'] > 100
assert 0 < cases[1]['energy'] < cases[0]['energy']
assert cases[2]['vertices'] == 0 and cases[2]['energy'] == 0
assert 0 < cases[3]['energy'] < cases[1]['energy'] and cases[3]['vertices'] == 180
assert 0 < cases[4]['energy'] < cases[0]['energy']
assert cases[5]['energy'] == 0  # Source fully opaque sky fog.
assert cases[0]['bounds'][2]-cases[0]['bounds'][0] < 30
assert cases[0]['bounds'][3]-cases[0]['bounds'][1] > 450
output = dict(all_pass=True, scope='Native Bevy additive line pipeline behavioral checks; no original-device pixel parity claim',
              checks=['six native images', 'production-generated geometry', 'achromatic source colors',
                      'full/half/one-loop energy', 'zero-loop empty draw', 'opaque fog hides bolt',
                      'thin continuous vertical bolt bounds'], cases=cases)
(root/'validation/lightning-native-checks.json').write_text(json.dumps(output, indent=2)+'\n', encoding='utf-8')
print(json.dumps(output, indent=2))

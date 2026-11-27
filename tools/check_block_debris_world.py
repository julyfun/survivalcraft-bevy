"""Behavioral GPU visibility/resource checks; not original-device pixel parity."""
import argparse
import json
from pathlib import Path
import numpy as np
from PIL import Image

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--save', type=Path, required=True)
args = parser.parse_args()
r = json.loads((root/'validation/block-debris-world-report.json').read_text(encoding='utf-8'))
assert r['production_authority'] and not r['render_injection'] and not r['post_transfer_position_injection']
s = r['submission']
assert s['target_removed'] and s['camera'] == [.5, 66.54875183105469, 4.5]
assert s['direction'] == [0, 0, -1]
partial = r['capture'].get('partial_hits', 0)
assert s['display']['received'] == r['capture']['received'] == 1+partial
assert s['display']['created_particles'] == r['capture']['created_particles'] == 50+r['capture'].get('partial_particles', 0)
assert r['capture'].get('completed_particles', 50) == 50
assert s['display']['active_particles'] > 20
assert r['final']['active_particles'] == r['final']['systems'] == 0
assert r['final']['clock']-r['capture']['clock'] >= 4.9
rgb = np.asarray(Image.open(root/'validation/block-debris-world.png').convert('RGB')).astype(float)
assert rgb.shape == (720, 1180, 3)
luma = rgb.mean(axis=2)
edges = np.abs(4*luma[1:-1, 1:-1]-luma[1:-1, :-2]-luma[1:-1, 2:]-luma[:-2, 1:-1]-luma[2:, 1:-1])
# Upper projected burst area contains sky and fine glass edges. Same-size side
# sky control excludes terrain, leaves, hand and reticle. Cloud drift is smooth.
burst = edges[185:265, 420:740] > 20
control = edges[185:265, 20:340] > 20
ys, xs = np.nonzero(burst)
assert len(xs) > 100 and len(xs) > 5*int(control.sum())
assert int(xs.max()-xs.min()) > 100 and int(ys.max()-ys.min()) > 30
saved = json.loads(args.save.read_text(encoding='utf-8'))
assert dict((tuple(p), v) for p, v in saved['edits'])[(0, 66, 1)] == 0
assert saved['blast']['state']['next_debris'] == 2+partial
assert saved['players']['1']['view']['mining'] is None
report = dict(all_pass=True, production_authority=True, render_injection=False,
              scope='Native Bevy visibility/resource behavior, separate original managed geometry oracle',
              checks=['ordinary Input destroys glass on authority', 'one 50-particle source burst received',
                      'actual fine glass edges visible in projected sky area', 'side sky control stays smooth',
                      'source TTL retires entities and mesh assets', 'event sequence and destruction saved'],
              burst_edge_pixels=int(burst.sum()), sky_control_edge_pixels=int(control.sum()),
              final_systems=0, final_active_particles=0)
(root/'validation/block-debris-world-checks.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))

"""Native authority-driven mining behavior; not original-device pixel parity."""
import argparse
import json
from pathlib import Path
import numpy as np
from PIL import Image

root = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--save', type=Path, required=True)
args = p.parse_args()
partial = json.loads((root/'validation/miner-partial-report.json').read_text(encoding='utf-8'))
complete = json.loads((root/'validation/miner-world-report.json').read_text(encoding='utf-8'))
assert partial['production_authority'] and partial['target_still_present'] and not partial['render_injection']
assert 0 < partial['poking'] <= 1 and 0 < partial['mining'][1] < 1
assert partial['dig_time'] > 0
# Readback callbacks may observe later snapshots. The post-presentation ledger
# records actual visibility before and after the source threshold instead.
gates = complete['crack_visibility_samples']
before = [s for s in gates if 0 <= s['dig_time'] < .2]
after = [s for s in gates if s['dig_time'] > .2 and s['progress'] > 0]
assert before and all(not s['visible'] for s in before)
assert after and all(s['visible'] for s in after)
assert partial['display']['partial_hits'] >= 1 and partial['display']['completed_breaks'] == 0
assert partial['display']['partial_particles'] == 17*partial['display']['partial_hits']
x, y, z = partial['hand_translation']
amount = (y+.3)/.2
assert .05 < amount < 1.01 and abs(x-(.25-.1*amount)) < 1e-6 and abs(z-(-.05-.05*amount)) < 1e-6
assert abs(sum(q*q for q in partial['hand_rotation'])-1) < 1e-5
assert complete['production_authority'] and not complete['render_injection'] and not complete['post_transfer_position_injection']
assert complete['submission']['target_removed']
assert complete['submission']['camera'] == [.5, 66.54875183105469, 4.5]
final = complete['final']
assert final['poking'] == 0 and final['mining'] is None
assert final['dig_time'] == 0 and not final['cracks_visible']
display = final['display']
assert display['partial_hits'] == 12 and display['partial_particles'] == 204
assert display['completed_breaks'] == 1 and display['completed_particles'] == 50
assert display['received'] == 13 and display['created_particles'] == 254
assert display['systems'] == display['active_particles'] == 0
rgb = np.asarray(Image.open(root/'validation/miner-world.png').convert('RGB')).astype(float)
assert rgb.shape == (720, 1180, 3)
assert Image.open(root/'validation/miner-partial.png').size == (1180, 720)
v = rgb.mean(axis=2)
edges = np.abs(4*v[1:-1, 1:-1]-v[1:-1, :-2]-v[1:-1, 2:]-v[:-2, 1:-1]-v[2:, 1:-1])
burst, control = edges[185:265, 420:740] > 20, edges[185:265, 20:340] > 20
assert int(burst.sum()) > 100 and int(burst.sum()) > 5*int(control.sum())
saved = json.loads(args.save.read_text(encoding='utf-8'))
assert dict((tuple(p), value) for p, value in saved['edits'])[(0, 66, 1)] == 0
assert saved['blast']['state']['next_debris'] == 14
assert saved['players']['1']['view']['mining'] is None and saved['players']['1']['view']['poking'] == 0
report = dict(all_pass=True, production_authority=True, render_injection=False,
              scope='Native input/phase/hand increment and particles; no full first-person-animation or original GPU claim',
              checks=['partial hit leaves glass intact', 'cracks wait beyond source 0.2-second threshold', 'server poke phase drives visible hand increment',
                      '12 partial bursts of 17 followed by 50 full-break fragments',
                      'actual glass edges visible with smooth sky control',
                      'animation, particles and meshes retire', 'destruction and event sequence saved'],
              partial_hits=12, partial_particles=204, completed_particles=50,
              burst_edge_pixels=int(burst.sum()), sky_control_edge_pixels=int(control.sum()),
              hand_increment_amount=amount, final_systems=0)
report['crack_samples_before_threshold'] = len(before)
report['crack_samples_after_threshold'] = len(after)
(root/'validation/miner-world-checks.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))

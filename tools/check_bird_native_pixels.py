"""Check localized bird pixels against a negative-control sky region in native captures."""
import argparse
import hashlib
import json
from pathlib import Path
from PIL import Image


def measure(image):
    raw = image.convert('RGB').crop((250, 170, 750, 520)).tobytes()
    foreground, background = 0, 0
    for index, (r, g, b) in enumerate(zip(raw[0::3], raw[1::3], raw[2::3])):
        x, y = 250 + index % 500, 170 + index // 500
        if 580 <= x <= 600 and 350 <= y <= 375:
            continue
        # Plain darkness also counts blue sky. Birds supply darker warm/neutral
        # pixels; require them near the tracked creature and nowhere in the sky
        # outside that region. This is a private-course visibility check.
        if r + g + b < 300 and r >= b * .85 and g >= b * .75:
            if 500 <= x <= 740 and 250 <= y <= 460:
                foreground += 1
            else:
                background += 1
    assert foreground >= 50, ('Bird outside tracked region or invisible', foreground)
    assert background == 0, ('Sky negative control contains foreground pixels', background)
    return dict(foreground_pixels=foreground, negative_control_pixels=background)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--native-dir', type=Path, required=True)
    args = parser.parse_args()
    directory = args.native_dir.resolve()
    report = json.loads((directory / 'report.json').read_bytes())
    assert hashlib.sha256(args.binary.read_bytes()).hexdigest() == report['binary_sha256']
    checked = []
    for case in report['cases']:
        for index in range(2):
            path = directory / case['template'] / f"bird-native-{case['template']}-{index}.png"
            with Image.open(path) as image:
                assert image.size == (1180, 720)
                values = measure(image)
            checked.append(dict(template=case['template'], index=index,
                                image_sha256=hashlib.sha256(path.read_bytes()).hexdigest(), **values))
    output = directory / 'pixel-check.json'
    encoded = json.dumps(dict(binary_sha256=report['binary_sha256'], images=checked,
                              sky_negative_controls=True), indent=2) + '\n'
    if output.exists():
        assert output.read_text(encoding='utf8') == encoded, 'Existing evidence changed'
    else:
        output.write_text(encoded, encoding='utf8')
    print(json.dumps(checked))

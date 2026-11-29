"""Lossless, hashed storage for verbose native per-frame diagnostics."""
import gzip
import hashlib
import json
from pathlib import Path


def read_samples(report, report_path):
    value = report['render_samples']
    if isinstance(value, list):
        return value
    path = Path(report_path).parent / value['file']
    assert path.parent.resolve() == Path(report_path).parent.resolve()
    compressed = path.read_bytes()
    assert hashlib.sha256(compressed).hexdigest() == value['gzip_sha256']
    raw = gzip.decompress(compressed)
    assert hashlib.sha256(raw).hexdigest() == value['decoded_sha256']
    samples = json.loads(raw)
    assert len(samples) == value['samples']
    return samples


def compact_report(report_path, report):
    path = Path(report_path)
    samples = read_samples(report, path)
    raw = (json.dumps(samples, ensure_ascii=False, separators=(',', ':')) + '\n').encode('utf8')
    compressed = gzip.compress(raw, compresslevel=9, mtime=0)
    data_path = path.with_name(path.stem + '-render.json.gz')
    data_path.write_bytes(compressed)
    compact = dict(report)
    compact['render_samples'] = dict(file=data_path.name, samples=len(samples),
        gzip_sha256=hashlib.sha256(compressed).hexdigest(), decoded_sha256=hashlib.sha256(raw).hexdigest())
    assert read_samples(compact, path) == samples
    path.write_text(json.dumps(compact, indent=2, ensure_ascii=False) + '\n', encoding='utf8', newline='\n')

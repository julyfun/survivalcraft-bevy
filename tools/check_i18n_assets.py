"""Validate locale registration, pinned font provenance and translated glyph coverage.
Requires fonttools (developer verification only); no network access.
"""
import hashlib, json, subprocess, sys
from pathlib import Path
from fontTools.ttLib import TTFont
ROOT=Path(__file__).resolve().parents[1]
manifest=json.loads((ROOT/'assets/locales/manifest.json').read_text(encoding='utf8'))
assert manifest['schema_version']==1 and manifest['source_locale']=='en-US'
assert manifest['domains']['ui']==dict(required=True,variables_must_match=True)
assert manifest['domains']['items']['fallback']=='en-US'
locales=manifest['locales'];assert len({x['id'] for x in locales})==len(locales)
font_root=ROOT/'assets/fonts/NotoSansSC'
provenance=json.loads((font_root/'provenance.json').read_text(encoding='utf8'))
assert provenance['license']=='OFL-1.1' and provenance['unmodified'] is True
for entry in provenance['files']:
 data=(font_root/entry['file']).read_bytes()
 assert len(data)==entry['bytes'] and hashlib.sha256(data).hexdigest()==entry['sha256'],entry['file']
 assert provenance['commit'] in entry['source'],entry['source']
results=[]
for locale in locales:
 files=sorted((ROOT/'assets/locales'/locale['id']).glob('*.ftl'))
 assert {p.stem for p in files}==set(manifest['domains']),locale['id']
 font_path=(ROOT/'assets'/locale['unicode_font']).resolve()
 assert font_path.is_relative_to((ROOT/'assets/fonts').resolve())
 font=TTFont(font_path);cmap=font.getBestCmap()
 # All non-ASCII text, including translator comments, must have drawable glyphs.
 chars={ord(c) for p in files for c in p.read_text(encoding='utf8') if not c.isascii() and not c.isspace()}
 missing=sorted(chars-set(cmap));assert not missing,(locale['id'],missing)
 results.append(dict(locale=locale['id'],non_ascii_codepoints=len(chars),missing_glyphs=missing,font=locale['unicode_font']))
 font.close()
subprocess.run([sys.executable,str(ROOT/'tools/update_item_locale.py'),'--check'],cwd=ROOT,check=True)
report=dict(font_provenance_verified=True,locales=results,differences=[])
(ROOT/'validation/i18n-assets-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report,indent=2))

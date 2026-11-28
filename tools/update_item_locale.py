"""Deterministic English item catalog from the pinned original metadata."""
import argparse,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--check',action='store_true');a=p.parse_args()
seen={}
for e in json.loads((ROOT/'src/data/creative24.json').read_bytes())['entries']:seen.setdefault(e['value'],e['name'])
text='# Generated source item names. Run tools/update_item_locale.py; do not use English text as an ID.\n'+''.join('item-v-'+str(v)+' = { '+json.dumps(n,ensure_ascii=False)+' }\n' for v,n in sorted(seen.items()))
path=(ROOT/'assets/locales/en-US/items.ftl')
if a.check:assert path.read_text(encoding='utf8')==text,'English source item catalog is stale'
else:path.write_text(text,encoding='utf8')
print(json.dumps(dict(source_item_messages=len(seen),matches=True)))

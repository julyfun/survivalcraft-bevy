"""Check scripted native rendering, restoration and absence of segmentation errors."""
import argparse,json
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--log',type=Path,required=True);a=p.parse_args()
log=a.log.read_text(encoding='utf8',errors='replace')
for forbidden in ['ICU4X data error','No segmentation model','panicked at','Validation Error','Font not found','Missing glyph']:
 assert forbidden not in log,forbidden
r=json.loads((ROOT/'validation/i18n-native-report.json').read_bytes());s=r['states']
assert r['scripted_presentation_replay'] and not r['physical_input_claimed']
assert r['hidden_private_window'] and not r['client_preferences_written']
assert r['settings_L_used_production_input_handler'] and not r['server_or_inventory_injection']
assert [x['locale'] for x in s]==['en-US','zh-CN','zh-CN','zh-CN','en-US','en-US']
assert all(x['inventory']==s[0]['inventory'] for x in s)
def has_han(text):
 return any('\u3400'<=letter<='\u9fff' for letter in text)
for state in s:
 layouts=state['unicode_layouts']
 assert state['fallback_font_nodes']==sum(layout['fallback'] for layout in layouts)
 if state['locale']=='zh-CN':
  assert any(layout['glyphs']>0 and layout['fallback'] and has_han(layout['text']) for layout in layouts)
 else:
  assert all(not has_han(layout['text']) for layout in layouts)
assert s[0]['unicode_layouts']==s[-1]['unicode_layouts']
for label in ['Handcrafting','Inventory']:
 before=next(x for x in s[0]['bitmap_labels'] if x['text']==label)
 after=next(x for x in s[-1]['bitmap_labels'] if x['text']==label)
 assert before==after,(before,after)
help_layout=next(x for x in s[3]['unicode_layouts'] if x['text'].startswith('WASD 移动'))
assert 0<help_layout['size'][0]<=1180*.85+1,help_layout
assert help_layout['size'][1]>36,help_layout
names=['en-inventory','zh-inventory','zh-settings','zh-help','en-settings','en-inventory-restored']
for name in names:
 with Image.open(ROOT/f'validation/i18n-{name}.png') as image:assert image.size==(1180,720)
report=dict(native_images=len(names),locale_switch_and_production_L=True,original_english_bitmap_bounds_restored=True,english_text_fonts_restored=True,replicated_inventory_unchanged=True,chinese_help_width=help_layout['size'][0],chinese_help_height=help_layout['size'][1],complex_script_segmentation_errors=0,differences=[])
(ROOT/'validation/i18n-native-check-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))

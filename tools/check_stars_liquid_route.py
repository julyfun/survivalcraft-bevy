"""Check real day/night star visibility across the ordinary deep-water route."""
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parent.parent
checks={}
for name,filename,night in [('day','stars-liquid-day-report.json',False),('night','liquid-fog-route-report.json',True)]:
    data=json.loads((ROOT/'validation'/filename).read_text(encoding='utf-8'))
    cases=data['cases']
    checks[name+'_normal_input_no_injection']=data['native_gpu_capture'] and not data['render_uniform_injection']
    checks[name+'_complete_route']=[c['name'] for c in cases]==['dry','shallow','deep','exited','faded']
    checks[name+'_actual_star_visibility']=[c['star_layer_visible'] for c in cases]==([True,False,False,True,True] if night else [False]*5)
    checks[name+'_actual_sky_component_counts']=[c['visible_sky'] for c in cases]==([6,0,0,6,6] if night else [5,0,0,5,5])
    checks[name+'_dive_over_eight_meters']=cases[2]['depths']['water']>=8
    checks[name+'_restored_sky_on_dry_platform']=cases[-1]['fog'] is None and cases[-1]['eye'][0]<-3.2
    if night:
        years=[c['calendar']['year'] for c in cases]
        checks[name+'_calendar_from_server']=all(c['calendar']['mode']==2 and .125<=c['calendar']['year']<.13 for c in cases) and years==sorted(years)
        checks[name+'_source_star_brightness_remains_available']=all(c['star_view']['visible'] and c['star_view']['brightness']>.99 for c in cases)
    else:
        checks[name+'_source_daylight_hides_stars']=all(not c['star_view']['visible'] and c['star_view']['brightness']==0 for c in cases)
report={'checks':checks,'scope':'Actual component visibility after sky update, rather than the earlier liquid-only counter. Two production local ServerApp routes with ordinary movement: day stars stay hidden, night stars hide underwater and return after swimming/jumping onto the platform. Calendar setting is fixed only in explicit pre-server course initialization.'}
(ROOT/'validation/stars-liquid-route-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2))
assert all(checks.values()),[k for k,v in checks.items() if not v]

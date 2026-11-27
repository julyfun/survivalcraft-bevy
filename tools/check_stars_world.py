"""Verify actual authority-driven night/day/rain star rendering and uniforms."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT=Path(__file__).resolve().parent.parent
checks={}
counts={}
for name,year,mode,raining in [('0-2-clear',.125,2,False),('2-2-clear',.625,2,False),('0-1-clear',.125,1,False),('0-2-rain',.125,2,True)]:
    d=json.loads((ROOT/f'validation/stars-world-native-{name}.json').read_text(encoding='utf-8'))
    sky=d['sky'];env=d['environment'];layer=d['actual_star_layer'];stars=sky['stars'];prefix=name+'_'
    image=np.asarray(Image.open(ROOT/f'validation/stars-world-native-{name}.png').convert('RGBA'))
    checks[prefix+'native_authority_no_injection']=d['native_gpu_capture'] and d['production_authority'] and not d['source_geometry_injection'] and not d['source_uniform_injection']
    checks[prefix+'authority_calendar_and_weather']=env['year']==year and env['mode']==mode and sky['input']['year']==year and sky['input']['time']==env['time_of_day'] and sky['input']['rain']==d['weather']['precipitation']
    checks[prefix+'session_clock_from_server']=abs(sky['game_time']-d['game_time'])<=1/30+1e-8 and d['game_time']>3 and d['elapsed']>304
    checks[prefix+'unchanged_authority_position']=bool(np.allclose(d['eye'],[.5 if raining else 3.5,66.54875,6.5],atol=.00001,rtol=0))
    checks[prefix+'original_mesh_and_additive_material']=layer['mesh_vertices']==1000 and layer['mesh_indices']==1500 and layer['alpha_mode_add'] and not layer['fog_enabled']
    expected=((1-sky['sky_light'])*(1-d['weather']['precipitation']))**2*(1-sky['sky_fog'])
    checks[prefix+'original_brightness_and_gate']=abs(stars['brightness']-expected)<1e-6 and abs(layer['uniform_alpha']-expected)<1e-6 and stars['visible']==layer['visible']==(expected>.01)
    season=-.4-.7*(.5-.5*math.cos((year-.125)*2*math.pi))
    rotation=-2*env['time_of_day']*math.pi
    rz=np.array([[math.cos(rotation),math.sin(rotation),0],[-math.sin(rotation),math.cos(rotation),0],[0,0,1]])
    rx=np.array([[1,0,0],[0,math.cos(season),math.sin(season)],[0,-math.sin(season),math.cos(season)]])
    checks[prefix+'original_time_and_season_rotation']=bool(np.allclose(np.array(stars['world'])[:3,:3],rz@rx,atol=8e-7,rtol=0) and np.allclose(stars['world'][3],[*d['eye'],1],atol=.00001,rtol=0))
    pole=[0,-math.sin(season),math.cos(season)]
    checks[prefix+'ordinary_look_faces_pole']=float(np.dot(pole,d['direction']))>.99999
    checks[prefix+'opaque_world_with_hud']=bool(image.shape==(720,1180,4) and (image[...,3]==255).all() and image[615:700,350:800,:3].std()>20)
    if mode==2 and not raining:
        # The celestial orbit is perpendicular to the pole; high bright points
        # in this view come from the star layer, away from the HUD and terrain.
        count=int((image[30:550,:,:3].max(axis=2)>65).sum());counts[name]=count
        checks[prefix+'visible_night_star_pixels']=count>150
    else:
        checks[prefix+'day_or_full_rain_hides_stars']=not stars['visible'] and expected==0
        checks[prefix+'expected_precipitation']=(d['weather']['precipitation']==1) if raining else (d['weather']['precipitation']==0)
report={'checks':checks,'night_bright_pixel_counts':counts,'scope':'Production local ServerApp/calendar/weather snapshots, ordinary look inputs and original generated star mesh. No position/geometry/uniform injection. Night pole view excludes sun/moon orbit; independent uniform/orbit/mesh checks accompany native pixels. Not whole-scene source-pixel equality.'}
(ROOT/'validation/stars-world-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2))
assert all(checks.values()),[k for k,v in checks.items() if not v]

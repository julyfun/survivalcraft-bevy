"""Independent original-buffer raster rays for original WARP and Bevy stars."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
source = json.loads((ROOT/'tests/fixtures/stars24/reference.json').read_text(encoding='utf-8'))
vertices = source['vertices']
local = np.array([v['p'] for v in vertices])
uvs = np.array([v['uv'] for v in vertices])
colors = np.array([v['color'] for v in vertices])/255
indices = np.array(source['indices']).reshape(-1, 3)
raw_texture = np.asarray(Image.open(ROOT/'assets/imported/Textures/Star.png').convert('RGBA'), dtype=float)/255


def linear(rgb):
    return np.where(rgb<=.04045, rgb/12.92, ((rgb+.055)/1.055)**2.4)


def srgb(rgb):
    rgb=np.clip(rgb, 0, 1)
    return np.where(rgb<=.0031308, rgb*12.92, 1.055*rgb**(1/2.4)-.055)


def texture(uv, enhanced):
    image=raw_texture.copy()
    if enhanced:
        image[..., :3]=linear(image[..., :3])
    h,w=image.shape[:2]
    p=uv*[w,h]-.5
    lo=np.floor(p).astype(int);f=p-lo
    out=np.zeros((len(uv),4))
    for dx,dy in [(0,0),(1,0),(0,1),(1,1)]:
        weight=(f[:,0] if dx else 1-f[:,0])*(f[:,1] if dy else 1-f[:,1])
        out+=image[np.clip(lo[:,1]+dy,0,h-1),np.clip(lo[:,0]+dx,0,w-1)]*weight[:,None]
    return out


def rays_and_pixels(s):
    eye=np.array(s['input']['eye'])
    forward=np.array(s['input']['direction']);forward/=np.linalg.norm(forward)
    right=np.cross(forward,[0,1,0]);right/=np.linalg.norm(right)
    up=np.cross(right,forward)
    points={(x,y) for y in range(25,720,50) for x in range(25,1180,65)}
    if s['visible']:
        world=np.array(s['world'])
        relative=local@world[:3,:3]+world[3,:3]-eye
        z=relative@forward
        px=590+(relative@right)/z*360/math.tan(math.radians(75)/2)
        py=360-(relative@up)/z*360/math.tan(math.radians(75)/2)
        for first in range(0,1000,4):
            ids=slice(first,first+4)
            if z[ids].min()<=.1:
                continue
            x0,x1=max(0,int(math.floor(px[ids].min()))-1),min(1180,int(math.ceil(px[ids].max()))+1)
            y0,y1=max(0,int(math.floor(py[ids].min()))-1),min(720,int(math.ceil(py[ids].max()))+1)
            points.update((x,y) for y in range(y0,y1) for x in range(x0,x1))
    # Include the interiors of both depth panels, including transparent star texels.
    points.update((x,y) for y in range(307,414,3) for x in range(547,634,3))
    pixels=np.array(sorted(points))
    tangent=math.tan(math.radians(75)/2)
    nx=(2*(pixels[:,0]+.5)/1180-1)*(1180/720)*tangent
    ny=(1-2*(pixels[:,1]+.5)/720)*tangent
    rays=forward+nx[:,None]*right+ny[:,None]*up
    return pixels,rays


def expected(s, pixels, rays, enhanced):
    out=np.zeros((len(pixels),3));hits=np.zeros(len(pixels),dtype=int)
    if not s['visible']:
        return out,hits
    world=np.array(s['world']);positions=local@world[:3,:3]+world[3,:3]
    eye=np.array(s['input']['eye'])
    vertex_colors=colors.copy()
    if enhanced:
        vertex_colors[:,:3]=linear(vertex_colors[:,:3])
    vertex_colors[:,3]*=s['color'][3]
    for a,b,c in indices:
        edge1,edge2=positions[b]-positions[a],positions[c]-positions[a]
        h=np.cross(rays,edge2);det=h@edge1
        reciprocal=np.divide(1.,det,out=np.zeros_like(det),where=abs(det)>1e-9)
        delta=eye-positions[a]
        u=(h@delta)*reciprocal;q=np.cross(delta,edge1)
        v=(rays@q)*reciprocal;distance=np.dot(edge2,q)*reciprocal
        hit=(abs(det)>1e-9)&(u>=0)&(v>=0)&(u+v<=1)&(distance>=.1)&(distance<=2400)
        if not hit.any():
            continue
        weights=np.stack([1-u[hit]-v[hit],u[hit],v[hit]],axis=1)
        color=(weights@vertex_colors[[a,b,c]])*texture(weights@uvs[[a,b,c]],enhanced)
        # Original SourceAlpha/One, including the shader's global alpha.
        out[hit]+=color[:,:3]*color[:,3,None]
        hits[hit]+=1
    return out,hits


def check_image(path,s,enhanced,control='none'):
    image=np.asarray(Image.open(path).convert('RGBA'),dtype=np.int16)
    assert image.shape==(720,1180,4) and (image[...,3]==255).all()
    pixels,rays=rays_and_pixels(s)
    result,hits=expected(s,pixels,rays,enhanced)
    inside=(pixels[:,0]>=540)&(pixels[:,0]<640)&(pixels[:,1]>=300)&(pixels[:,1]<420)
    if control=='near_opaque_occluder':
        result[inside]=[.1,.2,.3]
    elif control=='late_transparent_behind_stars':
        result[inside]=[.1,.2,.3]+result[inside]*.4
    target=np.rint((srgb(result) if enhanced else np.clip(result,0,1))*255).astype(np.int16)
    actual=image[pixels[:,1],pixels[:,0],:3]
    error=abs(actual-target).max(axis=1)
    report={'pixels':len(pixels),'star_ray_hits':int((hits>0).sum()),'star_hits_in_panel':int(((hits>0)&inside).sum()),'max_rgb_error':int(error.max()),'pixels_over_three':int((error>3).sum()),'visible':s['visible'],'control':control}
    if not s['visible']:
        assert image[:,:,:3].max()==0, path
    return report


original={}
for capture in source['native_captures']:
    s=source['samples'][capture['sample']]
    original[str(capture['sample'])]=check_image(ROOT/'tests/fixtures/stars24'/capture['file'],s,False)
bevy={}
native_path=ROOT/'validation/stars-native-report.json'
if native_path.exists():
    data=json.loads(native_path.read_text(encoding='utf-8'))
    assert data['native_gpu_capture'] and data['source_uniform_injection'] and not data['source_geometry_injection']
    for case in data['cases']:
        layer=case['actual_star_layer'];s=source['samples'][case['source_case']]
        assert layer['mesh_vertices']==1000 and layer['mesh_indices']==1500 and layer['alpha_mode_add'] and not layer['fog_enabled']
        assert layer['visible']==s['visible']
        if s['visible']:
            # Both are original f32 values; serde_json's Value representation
            # expands f32 to f64 digits, while PowerShell emits short f32 text.
            assert np.float32(layer['uniform_alpha'])==np.float32(s['color'][3])
        r=check_image(ROOT/f"validation/stars-native-{case['phase']}.png",s,True,case['control'])
        if case['control']!='none':
            assert r['star_hits_in_panel']>20
        bevy[str(case['phase'])]=r
report={'original_warp':original,'bevy':bevy,'original_warp_pixels':sum(v['pixels'] for v in original.values()),'bevy_pixels':sum(v['pixels'] for v in bevy.values()),'scope':'Actual original WARP device images and actual production Bevy star mesh/material. Independent rays through original uploaded buffers, original PNG bilinear sampling and SourceAlpha/One blend; original uses UNorm color, approved Bevy path uses linear color. Includes black/threshold/fog controls and separate GPU depth-read/no-write panels. No edge pixels excluded.'}
(ROOT/'validation/stars-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2))
bad=[(group,key,r) for group,values in [('original',original),('bevy',bevy)] for key,r in values.items() if r['pixels_over_three']]
assert not bad,bad

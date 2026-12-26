import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};
import constants::MATERIAL_BIND_GROUP;
struct AirFog {color:vec4<f32>,haze:vec4<f32>,layer:vec4<f32>,mirror:vec4<f32>}
@group(MATERIAL_BIND_GROUP) @binding(101) var<uniform> local_fog:AirFog;
@group(MATERIAL_BIND_GROUP) @binding(102) var<storage,read> shared_fog:AirFog;
fn mirror_discard(world_y: f32) -> bool {
    return shared_fog.mirror.y > 0.5 && view.world_position.y < shared_fog.mirror.x && world_y < shared_fog.mirror.x - 0.05;
}
fn near_pixel(pixel: vec2<f32>, weight: f32) -> bool {
    if weight <= 0.0 { return false; }
    if weight >= 255.0 { return true; }
    let u = fract(52.9829189 * fract(dot(floor(pixel), vec2(0.06711056, 0.00583715))));
    return u < weight / 255.0;
}

struct TerrainVertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @if(TERRAIN_LIGHT) @location(5) target_color: vec4<f32>,
    @if(TERRAIN_LIGHT) @location(6) previous_color: vec4<f32>,
}

struct TerrainSurface {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) fade: f32,
    @location(4) foliage: f32,
}

fn foliage_sway(world: vec3<f32>, weight: f32, time: f32) -> vec3<f32> {
    // Continuous world-space wave field so neighboring leaf corners move together with no seams.
    let gust = 0.70 + 0.30 * sin(time * 0.65 + world.x * 0.11 - world.z * 0.09);
    let phase = world.x * 0.85 + world.z * 0.65 + world.y * 0.45;
    let dx = (sin(time * 1.90 + phase) + 0.35 * sin(time * 3.10 + phase * 1.7)) * 0.062;
    let dz = (cos(time * 1.55 + phase * 0.9) + 0.30 * sin(time * 2.65 - phase * 1.3)) * 0.048;
    let dy = sin(time * 2.20 + phase * 1.2) * 0.016;
    return world + vec3<f32>(dx, dy, dz) * (weight * gust);
}

fn has_packed_sway(target_alpha: f32) -> bool {
    return target_alpha >= 0.5 && target_alpha < 0.999;
}

fn apply_foliage_sway(world: vec3<f32>, target_alpha: f32, time: f32) -> vec3<f32> {
    if has_packed_sway(target_alpha) {
        let sway = saturate((1.0 - target_alpha) * (255.0 / 127.0));
        return foliage_sway(world, sway, time);
    }
    return world;
}

fn terrain_world(v: TerrainVertex) -> vec3<f32> {
    let transform = mesh_functions::get_world_from_local(v.instance);
    return mesh_functions::mesh_position_local_to_world(transform, vec4<f32>(v.position, 1.0)).xyz;
}

fn terrain_surface(v: TerrainVertex, world: vec3<f32>) -> TerrainSurface {
    let tag = mesh_functions::get_tag(v.instance);
    var color = vec4<f32>(1.0);
    var foliage = 0.0;
    @if(TERRAIN_LIGHT) {
        let weight = f32(tag & 255u) / 255.0;
        let rgb = mix(v.target_color.rgb, v.previous_color.rgb, weight);
        // Packed alpha bytes [128, 255) encode GPU foliage wind sway; restore exact 1.0 alpha.
        foliage = select(0.0, 1.0, has_packed_sway(v.target_color.a));
        let alpha = select(v.target_color.a, 1.0, v.target_color.a >= 0.5);
        color = vec4<f32>(srgb_to_linear(rgb), alpha);
    }
    return TerrainSurface(position_world_to_clip(world), world, v.uv, color, bitcast<f32>(tag & ~255u), foliage);
}

fn terrain_fog(in: TerrainSurface) -> AirFog {
    var air = shared_fog;
    if in.fade < 0.0 {
        if !near_pixel(in.position.xy, -in.fade) { discard; }
    } else if in.fade > 0.0 && air.haze.y > 0.0 {
        let end = min(in.fade, air.haze.x + 1.0 / air.haze.y);
        air.haze.x = min(air.haze.x, end - 1.0);
        air.haze.y = 1.0 / (end - air.haze.x);
    }
    return air;
}
fn tile_uv(uv:vec2<f32>,center:vec2<f32>)->vec2<f32> {
    if center.x<0.0 {return uv;}
    let half_tile=vec2<f32>((0.5-0.001)/16.0);
    return clamp(uv,center-half_tile,center+half_tile);
}
fn parameters(base_alpha:f32)->AirFog {
    if local_fog.haze.w!=0.0 {return local_fog;}
    var air=shared_fog;
    air.color.w=base_alpha;
    air.layer.w=local_fog.layer.w;
    return air;
}
fn integral(air:AirFog,y:f32)->f32 {return smoothstep(air.layer.x,air.layer.y,y)*(air.layer.y-air.layer.x)+air.layer.x;}
fn factor(air:AirFog,eye:vec3<f32>,point:vec3<f32>)->f32 {
    let delta=eye-point;
    let distance=length(vec3<f32>(delta.x,delta.y*air.haze.z,delta.z));
    let t=clamp((eye.y-air.layer.x)/(air.layer.y-air.layer.x),0.0,1.0);
    var average=6.0*t*(1.0-t);
    if abs(delta.y)>0.00001 {average=(integral(air,eye.y)-integral(air,point.y))/delta.y;}
    var base=clamp(air.haze.y*(distance-air.haze.x),0.0,1.0);
    let extension = air.haze.w - 1.0;
    if extension > 0.0 {
        // Denser air near sea level, using physical distance so long view limits stay hazy.
        let scale = mix(1600.0, 3200.0, smoothstep(64.0, 192.0, point.y));
        let transmission = (1.0 - smoothstep(0.0, 1.0, base)) * exp2(-max(0.0, distance - air.haze.x) / scale);
        base = mix(base, 1.0 - transmission, extension);
    }
    return clamp(base+average*air.layer.z*distance,0.0,1.0);
}
fn linear_to_srgb(rgb:vec3<f32>)->vec3<f32> {
    let c=max(rgb,vec3<f32>(0.0));
    return select(1.055*pow(c,vec3<f32>(1.0/2.4))-vec3<f32>(0.055),c*12.92,c<=vec3<f32>(0.0031308));
}
fn srgb_to_linear(rgb:vec3<f32>)->vec3<f32> {
    let c=max(rgb,vec3<f32>(0.0));
    return select(pow((c+vec3<f32>(0.055))/1.055,vec3<f32>(2.4)),c/12.92,c<=vec3<f32>(0.04045));
}
fn model_shade(world_normal:vec3<f32>)->f32 {
    let n=normalize(world_normal);
    // Direction lengths encode the brightness of each terrain face.
    let l1=vec3<f32>(0.12,0.25,0.34);
    let l2=vec3<f32>(-0.12,0.25,-0.34);
    return min(0.5+max(dot(n,l1),0.0)+max(dot(n,l2),0.0),1.0);
}
fn multiply_srgb(a_lin:vec3<f32>,b_lin:vec3<f32>)->vec3<f32> {
    return linear_to_srgb(a_lin)*linear_to_srgb(b_lin);
}
fn apply_fog(air:AirFog,color:vec4<f32>,position:vec3<f32>,vertex_alpha:f32,srgb:bool)->vec4<f32> {
    // Terrain/particle shader uses v_color.a; model shader uses result.a.
    let opacity=select(air.color.w*vertex_alpha,color.a,air.layer.w>0.5);
    let fog_rgb=select(air.color.rgb,linear_to_srgb(air.color.rgb),srgb);
    return vec4<f32>(mix(color.rgb,fog_rgb*opacity,factor(air,view.world_position.xyz,position)),color.a);
}
fn apply(air:AirFog,color:vec4<f32>,position:vec3<f32>,vertex_alpha:f32)->vec4<f32> {
    return apply_fog(air,color,position,vertex_alpha,false);
}
fn apply_srgb(air:AirFog,color:vec4<f32>,position:vec3<f32>,vertex_alpha:f32)->vec4<f32> {
    return apply_fog(air,color,position,vertex_alpha,true);
}

import bevy_pbr::render::mesh_view_bindings::view;
import constants::MATERIAL_BIND_GROUP;
struct AirFog {color:vec4<f32>,haze:vec4<f32>,layer:vec4<f32>}
@group(MATERIAL_BIND_GROUP) @binding(101) var<uniform> air:AirFog;
fn enabled()->bool {return air.haze.w>0.0;}
fn integral(y:f32)->f32 {return smoothstep(air.layer.x,air.layer.y,y)*(air.layer.y-air.layer.x)+air.layer.x;}
fn factor(eye:vec3<f32>,point:vec3<f32>)->f32 {
    let delta=eye-point;
    let distance=length(vec3<f32>(delta.x,delta.y*air.haze.z,delta.z));
    let t=clamp((eye.y-air.layer.x)/(air.layer.y-air.layer.x),0.0,1.0);
    var average=6.0*t*(1.0-t);
    if abs(delta.y)>0.00001 {average=(integral(eye.y)-integral(point.y))/delta.y;}
    return clamp(clamp(air.haze.y*(distance-air.haze.x),0.0,1.0)+average*air.layer.z*distance,0.0,1.0);
}
fn apply(color:vec4<f32>,position:vec3<f32>,vertex_alpha:f32)->vec4<f32> {
    // Original terrain/particle shader uses v_color.a; ModelPsh uses result.a.
    let opacity=select(air.color.w*vertex_alpha,color.a,air.layer.w>0.5);
    return vec4<f32>(mix(color.rgb,air.color.rgb*opacity,factor(view.world_position.xyz,position)),color.a);
}

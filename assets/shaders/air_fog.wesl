import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard,apply_pbr_lighting,main_pass_post_lighting_processing},
    pbr_types::{STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
    mesh_view_bindings::view,
};
import constants::MATERIAL_BIND_GROUP;
struct AirFog { color:vec4<f32>, haze:vec4<f32>, layer:vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(100) var<uniform> air:AirFog;
fn integral(y:f32)->f32 {
    return smoothstep(air.layer.x,air.layer.y,y)*(air.layer.y-air.layer.x)+air.layer.x;
}
fn fog_factor(eye:vec3<f32>,point:vec3<f32>)->f32 {
    let delta=eye-point;
    let distance=length(vec3<f32>(delta.x,delta.y*air.haze.z,delta.z));
    // Continuous derivative limit avoids the original CPU's horizontal 0/0.
    let t=clamp((eye.y-air.layer.x)/(air.layer.y-air.layer.x),0.0,1.0);
    var average=6.0*t*(1.0-t);
    if abs(delta.y)>0.00001 {average=(integral(eye.y)-integral(point.y))/delta.y;}
    return clamp(clamp(air.haze.y*(distance-air.haze.x),0.0,1.0)+average*air.layer.z*distance,0.0,1.0);
}
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) is_front:bool)->FragmentOutput {
    var input=pbr_input_from_standard_material(in,is_front);
    input.material.base_color=alpha_discard(input.material.flags,input.material.alpha_cutoff,input.material.base_color);
    var out:FragmentOutput;
    if (input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT)==0u {out.color=apply_pbr_lighting(input);}
    else {out.color=input.material.base_color;}
    if air.haze.w>0.0 && (input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT)!=0u {
        input.material.flags=input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
        out.color=vec4<f32>(mix(out.color.rgb,air.color.rgb,fog_factor(view.world_position.xyz,input.world_position.xyz)),out.color.a);
    }
    out.color=main_pass_post_lighting_processing(input,out.color);
    return out;
}

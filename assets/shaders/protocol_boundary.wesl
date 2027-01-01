import bevy_pbr::render::{forward_io::{VertexOutput,FragmentOutput}, mesh_view_bindings::view};
import constants::MATERIAL_BIND_GROUP;
struct Volume { center: vec4<f32>, extent: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(0) var<uniform> volume: Volume;
@group(MATERIAL_BIND_GROUP) @binding(1) var glyph: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(2) var glyph_sampler: sampler;

fn grid(uv: vec2<f32>, size: f32, width: f32) -> f32 {
    let d = abs(fract(uv/size + 0.5) - 0.5) * size;
    let aa = max(fwidth(uv),vec2<f32>(0.001));
    let line = clamp((vec2<f32>(width) - d) / aa + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
    return max(line.x, line.y);
}

@fragment
fn fragment(input: VertexOutput) -> FragmentOutput {
    let p = input.world_position.xyz - volume.center.xyz;
    let normal = abs(input.world_normal);
    let cap = normal.y > 0.5;
    let wall = select(p.xy, p.zy, normal.x > 0.5);
    let uv = select(wall,p.xz,cap);
    let h = volume.extent.xyz;
    let bounds = select(select(h.xy,h.zy,normal.x > 0.5),h.xz,cap);
    let edge = bounds - abs(uv);
    let contact = select(abs(p.y + 2.), 32., cap);
    let dst = min(min(edge.x,edge.y),contact);
    let range = distance(input.world_position.xyz,view.world_position.xyz);
    let near = 1.0-smoothstep(3.5,9.,range);
    let fade = 1.0-smoothstep(10.,24.,range);
    let line = max(grid(uv,1.,0.008),grid(uv,0.5,0.0025)*0.45);
    let tile = fract((uv + vec2<f32>(0.,1.))/4.) - 0.5;
    let icon_uv = tile*vec2<f32>(10.,-10.) + vec2<f32>(44.5,50.5)/96.;
    let icon = textureSample(glyph,glyph_sampler,icon_uv).a * near;
    let glow = exp(-dst*9.);
    let sharp = 1.-smoothstep(0.006,0.02+fwidth(dst),dst);
    let color = mix(vec3<f32>(0.05,0.50,0.68),vec3<f32>(0.65,0.85,0.92),max(icon,0.25*sharp));
    let alpha = 0.028 + fade*line*0.15 + near*0.018 + icon*0.42 + 0.12*glow + sharp*0.46;
    var out: FragmentOutput;
    out.color=vec4<f32>(color,min(0.65,alpha));
    return out;
}

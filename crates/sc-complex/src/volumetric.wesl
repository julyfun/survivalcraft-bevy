import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;
import package::shaders::complex_atmosphere;

@if(!COMPOSITE)
struct VolumetricUniform {
    sun: vec4<f32>,
    fog: vec4<f32>,
    params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@if(MULTISAMPLED)
@group(0) @binding(1) var depth_tex: texture_depth_multisampled_2d;
@else
@group(0) @binding(1) var depth_tex: texture_depth_2d;

@if(COMPOSITE)
@group(0) @binding(2) var half_tex: texture_2d<f32>;
@else
@group(0) @binding(2) var<uniform> vol: VolumetricUniform;

@if(!COMPOSITE)
const MAX_MARCH_DIST: f32 = 2100.0;
@if(!COMPOSITE)
const STEPS: u32 = 24u;

fn load_raw_depth(px: vec2<i32>, dims: vec2<i32>) -> f32 {
    let clamped = clamp(px, vec2<i32>(0), dims - vec2<i32>(1));
    return textureLoad(depth_tex, clamped, 0);
}

@if(!COMPOSITE)
fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

@if(!COMPOSITE)
fn mie_lobe(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-3);
    return (1.0 - g2) / pow(denom, 1.5);
}

@if(!COMPOSITE)
fn probe_ridge(
    world_pos: vec3<f32>,
    sun_dir: vec3<f32>,
    probe_dist: f32,
    z_near: f32,
    full_dims: vec2<i32>,
) -> f32 {
    let p = world_pos + sun_dir * probe_dist;
    let clip = view.clip_from_world * vec4<f32>(p, 1.0);
    if clip.w <= 0.05 {
        return 1.0;
    }
    let ndc = clip.xyz / clip.w;
    if ndc.z <= 1e-6 || ndc.z >= 1.0 {
        return 1.0;
    }
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let border_w = smoothstep(0.0, 0.09, edge);
    if border_w <= 0.001 {
        return 1.0;
    }
    let probe_px = vec2<i32>(uv * vec2<f32>(full_dims));
    let d_buf = load_raw_depth(probe_px, full_dims);
    if d_buf <= ndc.z {
        return 1.0;
    }
    let z_p = z_near / ndc.z;
    let z_buf = z_near / max(d_buf, 1e-6);
    let diff = z_p - z_buf;
    let max_thick = 65.0 + 0.40 * z_p;
    if diff <= 0.4 || diff >= max_thick {
        return 1.0;
    }
    let occ = smoothstep(0.4, 3.5 + 0.05 * z_p, diff) * (1.0 - smoothstep(max_thick * 0.72, max_thick, diff));
    return 1.0 - occ * border_w;
}

@if(!COMPOSITE)
@fragment
fn raymarch(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let sun_dir = normalize(vol.sun.xyz);
    let sun_power = vol.sun.w;
    let extension = vol.fog.w;
    if extension <= 0.001 || sun_power <= 0.001 || sun_dir.y <= -0.04 {
        return vec4<f32>(0.0);
    }

    let full_dims = vec2<i32>(textureDimensions(depth_tex));
    let half_px = vec2<i32>(in.position.xy);
    let full_px = min(half_px * 2, full_dims - vec2<i32>(1));
    let raw_depth = load_raw_depth(full_px, full_dims);

    let ndc_xy = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let near_h = view.world_from_clip * vec4<f32>(ndc_xy, 1.0, 1.0);
    let near_world = near_h.xyz / near_h.w;
    let ray_vec = near_world - view.world_position;
    let near_dist = length(ray_vec);
    let ray_dir = ray_vec / max(near_dist, 1e-5);
    let z_near = view.clip_from_view[3][2];

    let sky_taper = select(1.0, 1.0 - smoothstep(-0.01, 0.14, ray_dir.y), raw_depth <= 1e-6);
    if sky_taper <= 0.005 {
        return vec4<f32>(0.0);
    }
    var scene_dist = select(MAX_MARCH_DIST, min(MAX_MARCH_DIST, near_dist / raw_depth), raw_depth > 1e-6);
    let sea_level = vol.params.x;
    // Blended near water does not write depth; clamp downward rays at sea level to match opaque horizon water.
    if view.world_position.y > sea_level + 0.05 && ray_dir.y < -1e-5 {
        let sea_hit = (sea_level - view.world_position.y) / ray_dir.y;
        if raw_depth <= 1e-6 || scene_dist > sea_hit {
            scene_dist = min(scene_dist, sea_hit);
        }
    }
    if scene_dist <= 2.0 {
        return vec4<f32>(0.0);
    }

    let cos_theta = dot(ray_dir, sun_dir);
    let phase = min(mie_lobe(cos_theta, 0.72) * 0.19, 1.18)
        + mie_lobe(cos_theta, 0.30) * 0.32
        + mie_lobe(cos_theta, -0.22) * 0.14
        + 0.32;

    let time = vol.params.y;
    let day = smoothstep(-0.04, 0.18, sun_dir.y);
    let shaft_color = mix(complex_atmosphere::sun_color(sun_dir), vec3<f32>(1.0, 0.85, 0.58), 0.48)
        * sun_power * day * sky_taper;

    let jitter = ign(in.position.xy);
    var inscatter = vec3<f32>(0.0);
    var trans = 1.0;
    var prev_t = 0.0;

    for (var i = 0u; i < STEPS; i++) {
        let u1 = (f32(i) + 1.0) / f32(STEPS);
        let u_mid = (f32(i) + jitter) / f32(STEPS);
        let t_end = scene_dist * (0.15 * u1 + 0.85 * u1 * u1);
        let t = scene_dist * (0.15 * u_mid + 0.85 * u_mid * u_mid);
        let dt = max(t_end - prev_t, 0.0);
        prev_t = t_end;

        let p = view.world_position + ray_dir * t;
        let alt = max(p.y - sea_level, 0.0);
        // Covers inland hills & mountain valleys (0..105m above sea level) out to 2.1 km for visible ridge & cloud-gap beams.
        let dist_taper = 1.0 - smoothstep(1350.0, MAX_MARCH_DIST, t);
        let mist_density = (exp(-max(alt - 10.0, 0.0) / 92.0) * 0.86 + exp(-alt / 210.0) * 0.14) * 0.00175 * dist_taper;
        if mist_density <= 1e-6 {
            continue;
        }

        let cloud_gap = complex_atmosphere::cloud_shaft_transmittance(p, sun_dir, time);
        if cloud_gap <= 0.02 {
            continue;
        }
        let ridge_near = probe_ridge(p, sun_dir, 22.0, z_near, full_dims);
        let ridge_mid = probe_ridge(p, sun_dir, 72.0, z_near, full_dims);
        let ridge_far = probe_ridge(p, sun_dir, 165.0, z_near, full_dims);
        let ridge_vis = min(min(ridge_near, ridge_mid), ridge_far);

        let shaft_beam = pow(cloud_gap, 1.30) * pow(ridge_vis, 1.25);
        if shaft_beam <= 0.005 {
            continue;
        }
        let step_ext = mist_density * dt;
        let step_scatter = (1.0 - exp(-step_ext)) * phase * 2.55;

        inscatter += trans * shaft_color * shaft_beam * step_scatter;
        trans *= exp(-step_ext * 0.24 * shaft_beam);
    }

    let soft_inscatter = inscatter / (vec3<f32>(1.0) + inscatter * 1.65);
    return vec4<f32>(soft_inscatter, clamp(1.0 - trans, 0.0, 0.28));
}

@if(COMPOSITE)
fn linear_dist(raw_depth: f32, z_near: f32) -> f32 {
    return select(40000.0, min(40000.0, z_near / raw_depth), raw_depth > 1e-6);
}

@if(COMPOSITE)
@fragment
fn composite(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let full_dims = vec2<i32>(textureDimensions(depth_tex));
    let half_dims = vec2<i32>(textureDimensions(half_tex));
    let full_px = clamp(vec2<i32>(in.position.xy), vec2<i32>(0), full_dims - vec2<i32>(1));
    let z_near = view.clip_from_view[3][2];
    let z_full = linear_dist(load_raw_depth(full_px, full_dims), z_near);

    let hp = (vec2<f32>(full_px) + 0.5) * 0.5 - 0.5;
    let base = vec2<i32>(floor(hp));
    let f = fract(hp);
    let bw = array<f32, 4>(
        (1.0 - f.x) * (1.0 - f.y),
        f.x * (1.0 - f.y),
        (1.0 - f.x) * f.y,
        f.x * f.y,
    );
    let offsets = array<vec2<i32>, 4>(
        vec2<i32>(0, 0),
        vec2<i32>(1, 0),
        vec2<i32>(0, 1),
        vec2<i32>(1, 1),
    );

    var sum = vec4<f32>(0.0);
    var w_sum = 0.0;
    var fallback = vec4<f32>(0.0);

    for (var k = 0u; k < 4u; k++) {
        let hc = clamp(base + offsets[k], vec2<i32>(0), half_dims - vec2<i32>(1));
        let val = textureLoad(half_tex, hc, 0);
        let anchor_px = min(hc * 2, full_dims - vec2<i32>(1));
        let z_tap = linear_dist(load_raw_depth(anchor_px, full_dims), z_near);
        let rel_diff = abs(z_full - z_tap) / max(1.5, 0.08 * z_full);
        let dw = exp2(-rel_diff * 14.0);
        let w = bw[k] * dw;
        sum += val * w;
        w_sum += w;
        fallback += val * bw[k];
    }

    return select(fallback, sum / w_sum, w_sum > 1e-4);
}

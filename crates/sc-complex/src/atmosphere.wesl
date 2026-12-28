// Shared world-space cloud field, directional lighting, water, and aerial perspective.

const CLOUD_BASE_Y: f32 = 520.0;
const CLOUD_THICKNESS: f32 = 215.0;
const CLOUD_SHADOW_Y: f32 = 595.0;
const CLOUD_STEPS: u32 = 32u;

fn unpack_sun(direction_to_light: vec3<f32>, illuminance_r: f32) -> vec4<f32> {
    let dir = normalize(direction_to_light);
    let power = select(0.0, saturate(illuminance_r / (3900.0 * max(dir.y, 1e-3))), dir.y > 0.0);
    return vec4<f32>(dir, power);
}

fn hash_noise(p: vec2<f32>) -> f32 {
    let cell = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    let x = 0x9e3779b9u;
    let z = 0x85ebca6bu;
    let h = cell.x * x + cell.y * z + vec4<u32>(0u, x, z, x + z);
    let bits = (h ^ (h >> vec4<u32>(16u))) * 0x7feb352du;
    let v = vec4<f32>(bits) * (2.0 / 4294967296.0) - 1.0;
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(mix(v.x, v.y, u.x), mix(v.z, v.w, u.x), u.y);
}

fn noise3(p: vec3<f32>) -> f32 {
    let cell = bitcast<vec3<u32>>(vec3<i32>(floor(p)));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let kx = 0x9e3779b9u;
    let ky = 0x85ebca6bu;
    let kz = 0xc2b2ae35u;
    let base = cell.x * kx + cell.y * ky + cell.z * kz;
    let h0 = base + vec4<u32>(0u, kx, ky, kx + ky);
    let h1 = h0 + vec4<u32>(kz);
    let b0 = (h0 ^ (h0 >> vec4<u32>(16u))) * 0x7feb352du;
    let b1 = (h1 ^ (h1 >> vec4<u32>(16u))) * 0x7feb352du;
    let v0 = vec4<f32>(b0) * (2.0 / 4294967296.0) - 1.0;
    let v1 = vec4<f32>(b1) * (2.0 / 4294967296.0) - 1.0;
    let z_mix = mix(v0, v1, vec4<f32>(u.z));
    return mix(mix(z_mix.x, z_mix.y, u.x), mix(z_mix.z, z_mix.w, u.x), u.y);
}

fn rotate_octave(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(p.x * 1.64 - p.y * 1.22, p.x * 1.22 + p.y * 1.64);
}

// Orthonormal 3D rotation scaled by 2.14 so multi-octave 3D FBM has zero axis-aligned artifacts.
fn rotate_octave3(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        p.y * 0.80 + p.z * 0.60,
       -p.x * 0.80 + p.y * 0.36 - p.z * 0.48,
       -p.x * 0.60 - p.y * 0.48 + p.z * 0.64,
    ) * 2.14;
}

fn cloud_wind(time: f32) -> vec2<f32> {
    return vec2<f32>(time * 7.0, time * 2.9);
}

fn cloud_hg(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-3);
    return (1.0 - g2) / pow(denom, 1.5);
}

fn cloud_ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
}

// Broad wind-warped weather envelope (~250m..1800m) shared by sky clouds, ground shadows, and light shafts.
fn cloud_field_coarse(xz: vec2<f32>, time: f32) -> f32 {
    var p = (xz - cloud_wind(time)) * 0.00080;
    let n0 = hash_noise(p);
    p = rotate_octave(p + vec2<f32>(n0 * 0.26, -n0 * 0.19));
    let n1 = hash_noise(p);
    p = rotate_octave(p + vec2<f32>(n1 * 0.19, n0 * 0.16));
    let n2 = hash_noise(p);
    p = rotate_octave(p);
    let n3 = hash_noise(p);
    let fbm = n0 * 0.44 + n1 * 0.28 + n2 * 0.17 + n3 * 0.11;
    return smoothstep(-0.14, 0.35, fbm);
}

// Unified 3D rotated billow + cauliflower-erosion cumulus density (x = density, y = macro weather).
// Passing dt >= 50.0 evaluates the 2-octave mean-matched self-shadowing LOD; cached_weather >= 0.0 reuses 2D weather.
fn cloud_density_3d(p: vec3<f32>, h_t: f32, dt: f32, cached_weather: f32, time: f32) -> vec2<f32> {
    if h_t <= 0.0 || h_t >= 1.0 {
        return vec2<f32>(0.0, 0.0);
    }
    let weather = select(
        cloud_field_coarse(p.xz - vec2<f32>(h_t * 38.0, h_t * 16.0), time),
        cached_weather,
        cached_weather >= 0.0,
    );
    if weather <= 0.01 {
        return vec2<f32>(0.0, 0.0);
    }
    let base_taper = smoothstep(0.0, 0.10, h_t);
    let top_cap = 1.0 - smoothstep(0.24 + 0.66 * weather, 0.50 + 0.50 * weather, h_t);
    let envelope = pow(weather, 0.80) * base_taper * top_cap;
    if envelope <= 0.01 {
        return vec2<f32>(0.0, weather);
    }
    let wind3 = vec3<f32>(time * 7.0, time * 0.45, time * 2.9);
    var q = (p - wind3) * 0.0044;
    let s0 = noise3(q);
    // |s| forms rounded cumulus domes separated by sharp V-shaped zero-crossing creases (2x spatial frequency).
    let b0 = mix(s0 * 0.5 + 0.5, saturate(abs(s0) * 1.62), 0.50);

    let w1 = 1.0 - smoothstep(48.0, 105.0, dt);
    var b1 = 0.45;
    var s1 = 0.0;
    if w1 > 0.01 {
        q = rotate_octave3(q + vec3<f32>(s0 * 0.18, -s0 * 0.12, s0 * 0.15));
        s1 = noise3(q);
        b1 = mix(0.45, mix(s1 * 0.5 + 0.5, saturate(abs(s1) * 1.62), 0.52), w1);
    }
    let base_fbm = b0 * 0.58 + b1 * 0.42;

    // Mean-matched 3D cauliflower puff detail (~0.40 mean), strictly band-limited to |noise3|'s doubled Nyquist frequency.
    var puff_detail = 0.40;
    let w2 = 1.0 - smoothstep(21.0, 46.0, dt);
    if w2 > 0.01 {
        q = rotate_octave3(q + vec3<f32>(s1 * 0.16, s0 * 0.11, -s1 * 0.14));
        let s2 = noise3(q);
        let c2 = saturate(abs(s2) * 1.68);
        puff_detail = mix(0.40, c2, 0.48 * w2);

        let w3 = 1.0 - smoothstep(9.5, 21.0, dt);
        if w3 > 0.01 {
            q = rotate_octave3(q);
            let c3 = saturate(abs(noise3(q)) * 1.68);
            let w4 = 1.0 - smoothstep(4.5, 9.5, dt);
            var c4 = 0.40;
            if w4 > 0.01 {
                q = rotate_octave3(q);
                c4 = mix(0.40, saturate(abs(noise3(q)) * 1.68), w4);
            }
            puff_detail = c2 * 0.48 + mix(0.40, c3, w3) * 0.33 + c4 * 0.19;
        }
    }

    let base_shape = base_fbm - (mix(0.65, 0.21, envelope) + 0.06 * h_t);
    // Carve frothy cauliflower crevices and lacy wisps along outer cloud shells while keeping thick cores solid.
    let shell_mask = 1.0 - saturate(base_shape * 2.4);
    let erosion = (1.0 - puff_detail) * mix(0.31, 0.21, h_t) * shell_mask;
    let raw = max(base_shape + 0.09 - erosion, 0.0);
    let soft_knee = 0.085 + min(dt, 90.0) * 0.0016;
    return vec2<f32>(saturate((raw * raw / (raw + soft_knee)) * 3.25), weather);
}

// Transmittance of direct sunlight reaching terrain or water.
fn cloud_transmittance(world: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> f32 {
    let dy = max(CLOUD_SHADOW_Y - world.y, 40.0);
    let proj_xz = world.xz + sun_dir.xz * (dy / max(sun_dir.y, 0.20));
    let density = cloud_field_coarse(proj_xz, time);
    return 1.0 - 0.72 * density;
}

// High-contrast sunlit beam corridors (~24% area) for diagonal crepuscular light shafts.
fn cloud_shaft_transmittance(world: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> f32 {
    let dy = max(CLOUD_SHADOW_Y - world.y, 40.0);
    let proj_xz = world.xz + sun_dir.xz * (dy / max(sun_dir.y, 0.20));
    let density = cloud_field_coarse(proj_xz, time);
    let gap_open = 1.0 - smoothstep(0.02, 0.36, density);
    var p = (proj_xz - cloud_wind(time)) * 0.0028;
    let r0 = hash_noise(p);
    p = rotate_octave(p);
    let r1 = hash_noise(p);
    let ribbon = smoothstep(-0.04, 0.40, r0 * 0.60 + r1 * 0.40);
    return gap_open * ribbon;
}

fn sun_color(sun_dir: vec3<f32>) -> vec3<f32> {
    let mid_warm = 1.0 - smoothstep(0.22, 0.62, sun_dir.y);
    let low_sun = 1.0 - smoothstep(0.04, 0.28, sun_dir.y);
    let afternoon = mix(vec3<f32>(1.0, 0.94, 0.82), vec3<f32>(1.0, 0.85, 0.62), mid_warm);
    return mix(afternoon, vec3<f32>(1.0, 0.55, 0.22), low_sun);
}

fn overcast_sky_color(fog_linear: vec3<f32>, day: f32) -> vec3<f32> {
    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.002);
    // Luminous neutral-sage overcast canopy matching misty daylight rather than dark storm blue.
    let neutral = vec3<f32>(0.76, 0.80, 0.77) * (lum * 1.45 + 0.24 * day);
    return mix(fog_linear, neutral, day * 0.88);
}

fn horizon_scatter_color(fog_linear: vec3<f32>, sun_dir: vec3<f32>, view_dir: vec3<f32>, sun_power: f32) -> vec3<f32> {
    let day = smoothstep(-0.06, 0.16, sun_dir.y);
    let low_sun = 1.0 - smoothstep(0.06, 0.48, sun_dir.y);
    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.002);
    let clear_day = day * sun_power;
    let forward = pow(saturate(dot(
        normalize(vec3<f32>(view_dir.x, 0.0, view_dir.z) + vec3<f32>(1e-5, 0.0, 0.0)),
        normalize(vec3<f32>(sun_dir.x, 0.0, sun_dir.z) + vec3<f32>(1e-5, 0.0, 0.0))
    )), 1.6);
    // Warm golden-champagne horizon band from atmospheric Mie scattering.
    let warm_gold = mix(
        vec3<f32>(0.78, 0.79, 0.76),
        mix(vec3<f32>(1.00, 0.85, 0.64), vec3<f32>(1.08, 0.60, 0.26), low_sun),
        0.52 + 0.48 * forward,
    ) * (lum * 1.38 + 0.052 * clear_day);
    let overcast = overcast_sky_color(fog_linear, day);
    let base = mix(overcast, fog_linear, saturate(sun_power));
    return mix(base, warm_gold, clear_day * 0.88);
}

fn zenith_sky_color(fog_linear: vec3<f32>, sun_dir: vec3<f32>, sun_power: f32) -> vec3<f32> {
    let day = smoothstep(-0.06, 0.18, sun_dir.y);
    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.001);
    let azure = vec3<f32>(0.115, 0.275, 0.56) * (lum * 1.46 + 0.038 * day);
    let overcast = overcast_sky_color(fog_linear, day) * 0.96;
    return mix(overcast, azure, day * sun_power);
}

fn mid_sky_color(fog_linear: vec3<f32>, sun_dir: vec3<f32>, sun_power: f32) -> vec3<f32> {
    let day = smoothstep(-0.06, 0.18, sun_dir.y);
    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.001);
    let soft_azure = vec3<f32>(0.30, 0.46, 0.69) * (lum * 1.38 + 0.038 * day);
    let overcast = overcast_sky_color(fog_linear, day);
    return mix(overcast, soft_azure, day * sun_power);
}

fn sky_gradient(
    base_dome: vec3<f32>,
    fog_linear: vec3<f32>,
    ray_dir: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_power: f32,
) -> vec3<f32> {
    let day = smoothstep(-0.08, 0.16, sun_dir.y);
    let elev = max(ray_dir.y, 0.0);
    let zenith = zenith_sky_color(fog_linear, sun_dir, sun_power);
    let mid_sky = mid_sky_color(fog_linear, sun_dir, sun_power);
    let horizon = horizon_scatter_color(fog_linear, sun_dir, ray_dir, sun_power);
    let upper = mix(mid_sky, zenith, smoothstep(0.08, 0.65, elev));
    let horizon_band = exp(-elev * 15.0);
    let atmo = mix(upper, horizon, horizon_band);

    let alignment = max(dot(ray_dir, sun_dir), 0.0);
    let sun_vis = sun_power * smoothstep(-0.06, 0.10, sun_dir.y);
    let mie = (pow(alignment, 7.0) * 0.075 + pow(alignment, 38.0) * 0.26 + pow(alignment, 200.0) * 0.95) * sun_vis;
    let solar = sun_color(sun_dir) * mie;
    return mix(base_dome, atmo, day) + solar;
}

// Physical HDR solar disc rendered exclusively on the background sky dome so opaque clouds occlude it completely.
fn sun_photosphere(ray_dir: vec3<f32>, sun_dir: vec3<f32>, sun_power: f32) -> vec3<f32> {
    let alignment = max(dot(ray_dir, sun_dir), 0.0);
    let disc = smoothstep(0.9988, 0.99965, alignment) * 7.5 * sun_power * smoothstep(-0.02, 0.06, sun_dir.y);
    return sun_color(sun_dir) * disc;
}

// 3D volumetric cumulus raymarch with multi-range self-shadowing, dark cloud bases, and silver linings.
fn render_clouds(
    eye: vec3<f32>,
    ray_dir: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_power: f32,
    fog_linear: vec3<f32>,
    time: f32,
    pixel_xy: vec2<f32>,
    segment: u32,
) -> vec4<f32> {
    if ray_dir.y <= 0.006 {
        return vec4<f32>(0.0);
    }
    let anchor_y = clamp(eye.y, 62.0, CLOUD_BASE_Y - 70.0);
    let t_enter = (CLOUD_BASE_Y - anchor_y) / ray_dir.y;
    if t_enter <= 0.0 || t_enter > 32000.0 {
        return vec4<f32>(0.0);
    }
    let t_exit = (CLOUD_BASE_Y + CLOUD_THICKNESS - anchor_y) / ray_dir.y;
    // Traverse the full cloud slab height out to ~12 km so distant cumulus banks keep their sunlit white crowns.
    let march_len = min(t_exit - t_enter, 4300.0);
    let steps = select(CLOUD_STEPS, 16u, eye.y < 62.0);
    let inv_steps = 1.0 / f32(steps);
    // Front-weighted quadratic step schedule + gentle distance jitter damping eliminates both contour bands and edge stipple.
    let jitter_amp = mix(0.90, 0.55, smoothstep(3500.0, 14000.0, t_enter));
    let jitter = (cloud_ign(pixel_xy) - 0.5) * jitter_amp + 0.5;

    let day = smoothstep(-0.06, 0.16, sun_dir.y);
    let s_col = sun_color(sun_dir);
    let direct_color = s_col * (1.26 + 0.56 * sun_power) * day;
    let night_ambient = fog_linear * 0.85 + vec3<f32>(0.004, 0.007, 0.014);
    let horizon_bounce = horizon_scatter_color(fog_linear, sun_dir, ray_dir, sun_power);
    let day_bottom = mix(
        mix(fog_linear, vec3<f32>(0.16, 0.21, 0.29), 0.70),
        horizon_bounce,
        0.22,
    ) * mix(0.38, 0.62, sun_power);
    let bottom_amb = mix(overcast_sky_color(fog_linear, day) * 0.88, day_bottom, sun_power);
    let top_amb = mix(overcast_sky_color(fog_linear, day) * 1.06, mix(fog_linear, vec3<f32>(0.58, 0.72, 0.89), 0.72), sun_power);

    let cos_theta = dot(ray_dir, sun_dir);
    let sun_fwd = saturate(cos_theta);
    let silver_corona = (pow(sun_fwd, 7.0) * 0.95 + pow(sun_fwd, 28.0) * 1.65) * sun_power * day;
    let hg_fwd = (min(cloud_hg(cos_theta, 0.76) * 0.22, 1.8) + cloud_hg(cos_theta, 0.35) * 0.25)
        * sun_power * day;
    let hg_back = cloud_hg(cos_theta, -0.30) * 0.24 * sun_power * day;
    let phase = 0.52 + hg_fwd + hg_back;
    let powder_view = 1.0 - sun_fwd * sun_fwd;

    var accum_rgb = vec3<f32>(0.0);
    var trans = 1.0;
    let first = segment * (steps / 4u);
    for (var i = first; i < first + steps / 4u; i++) {
        let u = (f32(i) + jitter) * inv_steps;
        let s = u * (0.36 + 0.64 * u);
        let step_dt = march_len * inv_steps * (0.36 + 1.28 * u);
        let t = t_enter + march_len * s;
        let p = vec3<f32>(eye.x + ray_dir.x * t, anchor_y + ray_dir.y * t, eye.z + ray_dir.z * t);
        let h_t = (p.y - CLOUD_BASE_Y) / CLOUD_THICKNESS;
        let dw = cloud_density_3d(p, h_t, step_dt, -1.0, time);
        let d = dw.x;
        if d > 0.002 {
            let p1 = p + sun_dir * 34.0;
            let d1 = cloud_density_3d(p1, (p1.y - CLOUD_BASE_Y) / CLOUD_THICKNESS, 52.0, dw.y, time).x;
            var d2 = 0.0;
            var d3 = 0.0;
            if trans >= 0.16 {
                let p2 = p + sun_dir * 108.0;
                d2 = cloud_density_3d(p2, (p2.y - CLOUD_BASE_Y) / CLOUD_THICKNESS, 52.0, -1.0, time).x;
                let p3 = p + sun_dir * 235.0;
                d3 = cloud_density_3d(p3, (p3.y - CLOUD_BASE_Y) / CLOUD_THICKNESS, 52.0, -1.0, time).x;
            }

            let tau = d1 * 1.12 + d2 * 1.40 + d3 * 1.20 + d * (1.0 - h_t) * 1.05;
            let beer = exp(-tau * 2.05);
            // Powder-sugar crease relief sculpts sunlit cauliflower puffs while vanishing toward the solar corona.
            let powder = 1.0 - 0.44 * exp(-d * 4.5) * powder_view;
            let multi = exp(-tau * 0.44) * 0.36 * smoothstep(0.05, 0.84, h_t);
            let height_sun = mix(0.20, 1.0, smoothstep(0.04, 0.64, h_t));

            let day_amb = mix(bottom_amb, top_amb, smoothstep(0.05, 0.82, h_t))
                * (1.0 - 0.34 * saturate(tau * 0.40));
            let ambient = mix(night_ambient, day_amb, day);
            let direct = direct_color * (
                (beer * powder * height_sun + multi) * phase * (0.40 + 0.60 * sun_power)
                + silver_corona * exp(-tau * 0.95)
            );
            let sample_col = ambient + direct;

            let step_alpha = 1.0 - exp(-d * min(step_dt, 62.0) * 0.040);
            accum_rgb += trans * sample_col * step_alpha;
            trans *= 1.0 - step_alpha;
            if trans < 0.006 {
                trans = 0.0;
                break;
            }
        }
    }
    return vec4<f32>(accum_rgb, 1.0 - trans);
}

fn composite_clouds(
    eye: vec3<f32>,
    ray_dir: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_power: f32,
    fog_linear: vec3<f32>,
    sky_fog: f32,
    clouds: vec4<f32>,
) -> vec4<f32> {
    let coverage = clouds.a;
    let anchor_y = clamp(eye.y, 62.0, CLOUD_BASE_Y - 70.0);
    let t_enter = (CLOUD_BASE_Y - anchor_y) / max(ray_dir.y, 0.006);
    if coverage <= 0.001 {
        return vec4<f32>(0.0);
    }
    let fog_w = saturate(sky_fog);
    let horizon_fade = smoothstep(0.006, 0.036, ray_dir.y)
        * (1.0 - smoothstep(22000.0, 32000.0, t_enter));
    let final_alpha = coverage * horizon_fade * (1.0 - fog_w);
    if final_alpha <= 0.001 {
        return vec4<f32>(0.0);
    }
    let unpremul = clouds.rgb / max(coverage, 1e-4);
    let sky_bg = mix(sky_gradient(fog_linear, fog_linear, ray_dir, sun_dir, sun_power), fog_linear, fog_w);
    let blended = mix(sky_bg, unpremul, exp(-t_enter * 0.000075));
    return vec4<f32>(blended * final_alpha, final_alpha);
}

// Identical directional sun/sky + cloud-shadow lighting, overcast hemisphere bounce, and damp sheen.
fn shade_terrain_linear(
    base_linear: vec3<f32>,
    baked_color: vec3<f32>,
    face_normal: vec3<f32>,
    world: vec3<f32>,
    view_dir: vec3<f32>,
    fog_linear: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_power: f32,
    rain: f32,
    wet: f32,
    shadow_vis: f32,
    time: f32,
    foliage: f32,
) -> vec3<f32> {
    let day = smoothstep(-0.04, 0.20, sun_dir.y);
    // Gate outdoor sky/sun lighting on baked vertex light instead of a fixed world.y threshold
    // so deep mountain caves stay dark while low coastal valleys still receive sunlight.
    let sky_open = smoothstep(0.07, 0.48, max(max(baked_color.r, baked_color.g), baked_color.b));
    let outdoor = smoothstep(0.015, 0.08, max(max(baked_color.r, baked_color.g), baked_color.b));
    // Gentle sky-hemisphere ambient lift keeps dark conifers and shaded cliffs readable instead of pitch black.
    let luma = dot(base_linear, vec3<f32>(0.2126, 0.7152, 0.0722));
    let dark_lift = vec3<f32>(0.005, 0.009, 0.008) * (1.0 - smoothstep(0.004, 0.065, luma)) * day * outdoor;
    var lit = base_linear + dark_lift;

    let overcast_w = day * saturate(rain) * outdoor;
    if overcast_w > 0.001 {
        let up_bias = face_normal.y * 0.5 + 0.5;
        let hemi = mix(0.84, 1.12, up_bias);
        // Bright open clearings vs cool sheltered under-canopy grass during overcast rain.
        let canopy_contrast = mix(vec3<f32>(0.76, 0.84, 0.79), vec3<f32>(1.18, 1.20, 1.16), sky_open);
        lit *= mix(vec3<f32>(1.0), canopy_contrast * hemi, overcast_w);
    }

    let sun_weight = day * sun_power * outdoor;
    if sun_weight > 0.001 {
        let cloud_vis = cloud_transmittance(world, sun_dir, time);
        let sun_patch = smoothstep(0.28, 0.94, cloud_vis) * saturate(shadow_vis);
        let raw_ndotl = dot(face_normal, sun_dir);
        let solid_diffuse = smoothstep(0.0, 0.66, saturate(raw_ndotl));
        // Crossed grass and outer sprigs have near-vertical plane normals; bias upward and wrap both sides.
        let is_vertical_card = 1.0 - smoothstep(0.15, 0.45, abs(face_normal.y));
        let eff_n = normalize(mix(face_normal, vec3<f32>(0.0, 1.0, 0.0), is_vertical_card * 0.72));
        let wrapped = saturate((dot(eff_n, sun_dir) + 0.55) / 1.55);
        let back_trans = saturate(-raw_ndotl) * 0.28 * is_vertical_card;
        let foliage_diffuse = saturate(wrapped + back_trans);
        let diffuse = mix(solid_diffuse, foliage_diffuse, saturate(foliage));
        let slope_sun = (0.36 + 0.64 * diffuse) * sun_patch;
        let cool_shadow = vec3<f32>(0.54, 0.69, 0.92);
        let low_sun = 1.0 - smoothstep(0.08, 0.48, sun_dir.y);
        let warm_direct = mix(vec3<f32>(1.22, 1.15, 1.00), vec3<f32>(1.45, 1.05, 0.70), low_sun);
        let factor = mix(vec3<f32>(1.0), mix(cool_shadow, warm_direct, slope_sun), sun_weight);
        // AgX tonemapping handles highlight desaturation and roll-off without manual shoulders.
        lit *= factor;
    }

    // Lightweight exposure-gated rain wetness: subtle porous darkening + broad sky-Fresnel sheen.
    let wet_w = day * saturate(wet) * sky_open * smoothstep(0.08, 0.65, face_normal.y) * outdoor;
    if wet_w > 0.001 {
        lit *= mix(1.0, 0.88, wet_w);
        let ndotv = saturate(dot(face_normal, view_dir));
        let fresnel = 0.04 + 0.34 * pow(1.0 - ndotv, 4.0);
        let sheen_mask = smoothstep(0.015, 0.14, luma);
        lit += overcast_sky_color(fog_linear, day) * (wet_w * fresnel * sheen_mask * 0.22);
    }
    return lit;
}

// Progressive aerial perspective: analytic near-field rain mist + cool Rayleigh depth + warm golden horizon.
fn apply_aerial_linear(
    lit_linear: vec3<f32>,
    eye: vec3<f32>,
    world: vec3<f32>,
    fog_linear: vec3<f32>,
    base_fog_factor: f32,
    extension: f32,
    fog_density: f32,
    sun_dir: vec3<f32>,
    sun_power: f32,
    rain: f32,
) -> vec3<f32> {
    let delta = world - eye;
    let dist = length(delta);
    let ray_dir = delta / max(dist, 1e-4);
    let day = smoothstep(-0.06, 0.16, sun_dir.y);
    let mist_w = (1.0 - exp(-max(dist - 10.0, 0.0) * 0.0085)) * day * saturate(rain);
    let mist_tone = overcast_sky_color(fog_linear, day);
    let near_fog_col = mix(fog_linear, mist_tone, saturate(rain) * day * 0.85);

    if extension <= 0.001 {
        return mix(lit_linear, near_fog_col, max(base_fog_factor, mist_w));
    }

    let weather_haze = clamp((1.0 - sun_power) * 0.85 + fog_density * 24.0 + rain * 0.65, 0.0, 1.0);
    let valley = 1.0 - smoothstep(60.0, 175.0, world.y);
    let clear_rayleigh = 1.0 - exp(-max(dist - 240.0, 0.0) * (0.00018 + 0.00013 * valley));
    let horizon_close = smoothstep(2000.0, 12200.0, dist);
    let clear_weight = clamp(mix(clear_rayleigh * 0.76, 1.0, horizon_close), 0.0, 1.0);
    let weight = max(mix(clear_weight, max(clear_weight, base_fog_factor), weather_haze), mist_w);

    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.002);
    let rayleigh_blue = mix(fog_linear, vec3<f32>(0.28, 0.50, 0.80) * (lum * 1.40 + 0.03 * day), day * sun_power * 0.76);
    let mie_horizon = horizon_scatter_color(fog_linear, sun_dir, ray_dir, sun_power);
    let clear_tone = mix(rayleigh_blue, mie_horizon, smoothstep(900.0, 4400.0, dist));
    let haze_tone = mix(clear_tone, mist_tone, saturate(rain) * day * 0.90);

    let extended = mix(lit_linear, haze_tone, weight);
    return mix(mix(lit_linear, near_fog_col, max(base_fog_factor, mist_w)), extended, saturate(extension));
}

// Unified cerulean-sapphire water shading shared by near fluid (near_opacity < 1) and horizon water quads (1.0).
fn shade_water_surface(
    eye: vec3<f32>,
    world: vec3<f32>,
    normal: vec3<f32>,
    horizontal: f32,
    near_opacity: f32,
    sky_light: f32,
    climate_tint: vec3<f32>,
    fog_linear: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_power: f32,
    planar_rgb: vec3<f32>,
    planar_weight: f32,
    time: f32,
) -> vec4<f32> {
    let to_eye = eye - world;
    let dist = length(to_eye);
    let view_dir = to_eye / max(dist, 1e-4);

    let far_wave = smoothstep(40.0, 180.0, dist);
    let micro = vec2<f32>(
        hash_noise(world.xz * 0.16 + vec2<f32>(time * 0.8, -time * 0.5)),
        hash_noise(world.xz * 0.19 - vec2<f32>(time * 0.6, time * 0.9)),
    ) * 0.045 * far_wave * horizontal;
    let water_n = normalize(normal + vec3<f32>(micro.x, 0.0, micro.y));

    let refl_dir = reflect(-view_dir, water_n);
    let ndotv = saturate(dot(water_n, view_dir));
    let dist_rough = smoothstep(350.0, 3200.0, dist);
    let max_fresnel = mix(0.76, 0.34, dist_rough);
    let fresnel = 0.055 + max_fresnel * pow(1.0 - ndotv, 3.8);

    let day = smoothstep(-0.08, 0.14, sun_dir.y);
    let cloud_vis = mix(1.0, cloud_transmittance(world, sun_dir, time), day * sun_power);
    let sun_patch = smoothstep(0.28, 0.94, cloud_vis);

    let tint_mean = dot(climate_tint, vec3<f32>(0.3333));
    let biome_mod = select(vec3<f32>(1.0), mix(vec3<f32>(1.0), climate_tint / tint_mean, 0.15), tint_mean > 1e-3);
    let water_body = vec3<f32>(0.023, 0.145, 0.345) * biome_mod * sky_light * mix(0.54, 1.18, sun_patch);

    let pw = saturate(planar_weight);
    var refl_sky = vec3<f32>(0.0);
    if pw < 0.995 && horizontal > 0.005 {
        let refl_ray = normalize(vec3<f32>(refl_dir.x, max(refl_dir.y, 0.03), refl_dir.z));
        let elev = max(refl_ray.y, 0.0);
        refl_sky = mix(
            horizon_scatter_color(fog_linear, sun_dir, refl_ray, sun_power),
            mix(mid_sky_color(fog_linear, sun_dir, sun_power), zenith_sky_color(fog_linear, sun_dir, sun_power), smoothstep(0.08, 0.65, elev)),
            1.0 - exp(-elev * 15.0),
        );
        if refl_ray.y > 0.02 {
            let t_c = (CLOUD_SHADOW_Y - max(world.y, 62.0)) / refl_ray.y;
            if t_c > 0.0 && t_c < 22000.0 {
                let c_raw = cloud_field_coarse(world.xz + refl_ray.xz * t_c, time);
                let c_cov = c_raw * smoothstep(0.02, 0.12, refl_ray.y) * exp(-t_c * 0.00011);
                let rim = 1.0 - smoothstep(0.15, 0.72, c_raw);
                let c_day = mix(
                    mix(fog_linear, vec3<f32>(0.15, 0.20, 0.27), 0.65),
                    vec3<f32>(0.80, 0.85, 0.92) + sun_color(sun_dir) * (0.45 * sun_power),
                    0.30 + 0.70 * rim,
                );
                let c_col = mix(fog_linear * 0.85 + vec3<f32>(0.004, 0.007, 0.014), c_day, day);
                refl_sky = mix(refl_sky, c_col, c_cov * 0.58);
            }
        }
    }
    let sky_or_planar = mix(refl_sky, planar_rgb, pw);
    // Preserve clear shoreline terrain/cliff reflections even when looking downward into bays and canyons.
    let planar_floor = 0.30 * pw * (1.0 - smoothstep(180.0, 1200.0, dist));
    let refl_mix = saturate(max(fresnel * mix(1.0, 1.18, pw), planar_floor) * horizontal);

    let low_sun = 1.0 - smoothstep(0.05, 0.48, sun_dir.y);
    let sun_col = sun_color(sun_dir);
    let align = saturate(dot(refl_dir, sun_dir));
    let spec = (pow(align, 220.0) * (0.50 + 0.80 * low_sun) + pow(align, 720.0) * (1.8 + 2.2 * low_sun))
        * horizontal * day * sun_power * sun_patch;
    let glint = sun_col * spec;

    let alpha = mix(near_opacity, 1.0, refl_mix);
    let straight_rgb = (mix(water_body * near_opacity, sky_or_planar, refl_mix) + glint) / max(alpha, 1e-3);
    return vec4<f32>(straight_rgb, alpha);
}

// Shared world-space cloud field, directional lighting, water, and aerial perspective.

const CLOUD_ALTITUDE: f32 = 600.0;
const CLOUD_THICKNESS: f32 = 125.0;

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

fn rotate_octave(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(p.x * 1.64 - p.y * 1.22, p.x * 1.22 + p.y * 1.64);
}

fn cloud_wind(time: f32) -> vec2<f32> {
    return vec2<f32>(time * 7.0, time * 2.9);
}

// Smooth cumulus clusters (~480m scale) casting distinct shadows across valleys and bays.
fn cloud_field_coarse(xz: vec2<f32>, time: f32) -> f32 {
    var p = (xz - cloud_wind(time)) * 0.0019;
    let n0 = hash_noise(p);
    p = rotate_octave(p);
    let n1 = hash_noise(p);
    p = rotate_octave(p);
    let n2 = hash_noise(p);
    let fbm = n0 * 0.55 + n1 * 0.30 + n2 * 0.15;
    return smoothstep(0.05, 0.41, fbm);
}

fn cloud_field_detail(xz: vec2<f32>, height_t: f32, time: f32) -> f32 {
    var p = (xz - cloud_wind(time)) * 0.0019;
    let n0 = hash_noise(p);
    p = rotate_octave(p);
    let n1 = hash_noise(p);
    p = rotate_octave(p);
    let n2 = hash_noise(p);
    p = rotate_octave(p);
    let n3 = hash_noise(p);
    p = rotate_octave(p);
    let n4 = hash_noise(p);
    let fbm = n0 * 0.50 + n1 * 0.26 + n2 * 0.13 + n3 * 0.07 + n4 * 0.04;
    let profile = smoothstep(0.0, 0.24, height_t) * (1.0 - smoothstep(0.44, 1.0, height_t));
    let threshold = mix(0.30, 0.09, profile);
    return smoothstep(threshold, threshold + 0.28, fbm) * profile * 1.48;
}

// Transmittance of direct sunlight reaching terrain or water.
fn cloud_transmittance(world: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> f32 {
    let dy = max(CLOUD_ALTITUDE - world.y, 40.0);
    let proj_xz = world.xz + sun_dir.xz * (dy / max(sun_dir.y, 0.20));
    let density = cloud_field_coarse(proj_xz, time);
    return 1.0 - 0.70 * density;
}

// High-contrast sunlit beam corridors (~24% area) for diagonal crepuscular light shafts.
fn cloud_shaft_transmittance(world: vec3<f32>, sun_dir: vec3<f32>, time: f32) -> f32 {
    let dy = max(CLOUD_ALTITUDE - world.y, 40.0);
    let proj_xz = world.xz + sun_dir.xz * (dy / max(sun_dir.y, 0.20));
    var p = (proj_xz - cloud_wind(time)) * 0.0019;
    let n0 = hash_noise(p);
    p = rotate_octave(p);
    let n1 = hash_noise(p);
    p = rotate_octave(p);
    let n2 = hash_noise(p);
    p = rotate_octave(p);
    let n3 = hash_noise(p);
    let coarse = n0 * 0.55 + n1 * 0.30 + n2 * 0.15;
    let gap_open = 1.0 - smoothstep(0.04, 0.24, coarse);
    let ribbon = smoothstep(0.01, 0.42, n1 * 0.32 + n2 * 0.44 + n3 * 0.24);
    return gap_open * ribbon;
}

fn sun_color(sun_dir: vec3<f32>) -> vec3<f32> {
    let low_sun = 1.0 - smoothstep(0.05, 0.48, sun_dir.y);
    return mix(vec3<f32>(1.0, 0.94, 0.82), vec3<f32>(1.0, 0.55, 0.22), low_sun);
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
    return mix(fog_linear, warm_gold, clear_day * 0.88);
}

fn zenith_sky_color(fog_linear: vec3<f32>, sun_dir: vec3<f32>, sun_power: f32) -> vec3<f32> {
    let day = smoothstep(-0.06, 0.18, sun_dir.y);
    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.001);
    let azure = vec3<f32>(0.115, 0.275, 0.56) * (lum * 1.46 + 0.038 * day);
    return mix(fog_linear * 0.55, azure, day * (0.45 + 0.55 * sun_power));
}

fn mid_sky_color(fog_linear: vec3<f32>, sun_dir: vec3<f32>, sun_power: f32) -> vec3<f32> {
    let day = smoothstep(-0.06, 0.18, sun_dir.y);
    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.001);
    let soft_azure = vec3<f32>(0.30, 0.46, 0.69) * (lum * 1.38 + 0.038 * day);
    return mix(fog_linear * 0.75, soft_azure, day * (0.45 + 0.55 * sun_power));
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
    let mie = (pow(alignment, 14.0) * 0.045 + pow(alignment, 72.0) * 0.20)
        * sun_power * smoothstep(-0.06, 0.10, sun_dir.y);
    let solar = sun_color(sun_dir) * mie;
    return mix(base_dome, atmo, day * (0.55 + 0.45 * sun_power)) + solar;
}

// Smooth noise-free 6-layer volumetric cumulus clouds with billowy 3D height drift.
fn render_clouds(
    eye: vec3<f32>,
    ray_dir: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_power: f32,
    fog_linear: vec3<f32>,
    sky_fog: f32,
    time: f32,
) -> vec4<f32> {
    if ray_dir.y <= 0.024 {
        return vec4<f32>(0.0);
    }
    let anchor_y = clamp(eye.y, 62.0, CLOUD_ALTITUDE - 110.0);
    let base_y = CLOUD_ALTITUDE - CLOUD_THICKNESS * 0.35;
    let t_base = (base_y - anchor_y) / ray_dir.y;
    if t_base <= 0.0 || t_base > 19000.0 {
        return vec4<f32>(0.0);
    }
    let step_y = CLOUD_THICKNESS / 6.0;
    let dt = step_y / max(ray_dir.y, 0.12);
    let day = smoothstep(-0.06, 0.16, sun_dir.y);
    let direct_color = sun_color(sun_dir) * (1.0 + 0.36 * sun_power) * day;
    let night_ambient = fog_linear * 0.85 + vec3<f32>(0.004, 0.007, 0.014);
    let day_ambient = mix(fog_linear, vec3<f32>(0.48, 0.65, 0.86), 0.72);
    let sky_fill = mix(night_ambient, day_ambient, day);
    let cos_theta = dot(ray_dir, sun_dir);
    let silver = pow(saturate(cos_theta), 8.0) * 0.45 * sun_power * day;

    var accum_rgb = vec3<f32>(0.0);
    var trans = 1.0;
    for (var i = 0u; i < 6u; i++) {
        let h_t = (f32(i) + 0.5) / 6.0;
        let sample_y = base_y + h_t * CLOUD_THICKNESS;
        let t = (sample_y - anchor_y) / ray_dir.y;
        // Shift upper cloud turfs gently with height so stacked layers form rounded 3D domes instead of flat contours.
        let dome_drift = vec2<f32>(h_t * 34.0, h_t * 21.0);
        let p_xz = eye.xz + ray_dir.xz * t + dome_drift;
        let d = cloud_field_detail(p_xz, h_t, time);
        if d > 0.004 {
            let sun_offset = sun_dir.xz * (42.0 / max(sun_dir.y, 0.22));
            let occ = cloud_field_detail(p_xz + sun_offset, min(h_t + 0.24, 0.95), time);
            let core_weight = smoothstep(0.08, 0.65, d);
            let self_lit = mix(0.96, exp(-occ * 1.45) * (0.46 + 0.54 * h_t), core_weight);
            let sample_col = sky_fill * mix(0.64, 0.95, h_t)
                + direct_color * (self_lit * (0.42 + 0.55 * sun_power) + silver * exp(-occ));
            let step_alpha = 1.0 - exp(-d * min(dt * 0.013, 0.95));
            accum_rgb += trans * sample_col * step_alpha;
            trans *= 1.0 - step_alpha;
            if trans < 0.03 {
                break;
            }
        }
    }
    let coverage = 1.0 - trans;
    if coverage <= 0.001 {
        return vec4<f32>(0.0);
    }
    let horizon_fade = smoothstep(0.024, 0.14, ray_dir.y) * exp(-t_base * 0.00013);
    let final_alpha = coverage * horizon_fade * (1.0 - saturate(sky_fog)) * 0.90;
    if final_alpha <= 0.001 {
        return vec4<f32>(0.0);
    }
    let unpremul = accum_rgb / max(coverage, 1e-4);
    let sky_bg = sky_gradient(fog_linear, fog_linear, ray_dir, sun_dir, sun_power);
    let blended = mix(sky_bg, unpremul, smoothstep(0.035, 0.18, ray_dir.y) * exp(-t_base * 0.000075));
    return vec4<f32>(blended * final_alpha, final_alpha);
}

fn boost_vibrancy_linear(rgb: vec3<f32>, amount: f32) -> vec3<f32> {
    var c = rgb;
    let green_dom = saturate((c.g - max(c.b * 1.25, c.r * 0.55)) / max(c.g, 1e-3));
    // Keep warm golden-olive chlorophyll energy so grass and oak crowns never clip into neon #00FF00.
    c = vec3<f32>(
        max(c.r, c.g * 0.21 * green_dom),
        c.g * (1.0 + 0.04 * green_dom),
        c.b + c.g * 0.028 * green_dom,
    );
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let peak = max(max(c.r, c.g), c.b);
    let midtone_mask = 1.0 - smoothstep(0.48, 0.85, peak);
    return max(mix(vec3<f32>(luma), c, 1.0 + amount * midtone_mask), vec3<f32>(0.0));
}

// Identical directional sun/sky + cloud-shadow lighting on near and horizon terrain.
fn shade_terrain_linear(
    base_linear: vec3<f32>,
    face_normal: vec3<f32>,
    world: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_power: f32,
    time: f32,
) -> vec3<f32> {
    let vibrant = boost_vibrancy_linear(base_linear, 0.14);
    let day = smoothstep(-0.04, 0.20, sun_dir.y);
    let above_ground = smoothstep(44.0, 58.0, world.y);
    // Gentle sky-hemisphere ambient lift keeps dark conifers and shaded cliffs readable instead of pitch black.
    let luma = dot(vibrant, vec3<f32>(0.2126, 0.7152, 0.0722));
    let dark_lift = vec3<f32>(0.005, 0.012, 0.011) * (1.0 - smoothstep(0.004, 0.065, luma)) * day * above_ground;
    let lifted = vibrant + dark_lift;

    let sun_weight = day * sun_power * above_ground;
    if sun_weight <= 0.001 {
        return lifted;
    }
    let cloud_vis = cloud_transmittance(world, sun_dir, time);
    let ndotl = saturate(dot(face_normal, sun_dir));
    let sun_patch = smoothstep(0.28, 0.94, cloud_vis);
    let slope_sun = (0.34 + 0.66 * smoothstep(0.0, 0.66, ndotl)) * sun_patch;
    let cool_shadow = vec3<f32>(0.50, 0.68, 0.95);
    let low_sun = 1.0 - smoothstep(0.08, 0.48, sun_dir.y);
    let warm_direct = mix(vec3<f32>(1.26, 1.18, 1.01), vec3<f32>(1.50, 1.06, 0.68), low_sun);
    let factor = mix(vec3<f32>(1.0), mix(cool_shadow, warm_direct, slope_sun), sun_weight);
    let raw_lit = lifted * factor;
    // Soft highlight shoulder prevents high-albedo snow and sand from blowing out to pure white.
    return raw_lit / (vec3<f32>(1.0) + max(raw_lit - vec3<f32>(0.64), vec3<f32>(0.0)) * 0.48);
}

// Progressive two-tone aerial perspective: crisp foreground, cool Rayleigh valley depth, warm golden horizon melt.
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
) -> vec3<f32> {
    if extension <= 0.001 {
        return mix(lit_linear, fog_linear, base_fog_factor);
    }
    let delta = world - eye;
    let dist = length(delta);
    let ray_dir = delta / max(dist, 1e-4);
    let day = smoothstep(-0.06, 0.16, sun_dir.y);

    let weather_haze = clamp((1.0 - sun_power) * 0.85 + fog_density * 24.0, 0.0, 1.0);
    let valley = 1.0 - smoothstep(60.0, 175.0, world.y);
    let clear_rayleigh = 1.0 - exp(-max(dist - 240.0, 0.0) * (0.00018 + 0.00013 * valley));
    let horizon_close = smoothstep(2000.0, 12200.0, dist);
    let clear_weight = clamp(mix(clear_rayleigh * 0.76, 1.0, horizon_close), 0.0, 1.0);
    let weight = mix(clear_weight, max(clear_weight, base_fog_factor), weather_haze);

    let lum = max(dot(fog_linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.002);
    let rayleigh_blue = mix(fog_linear, vec3<f32>(0.28, 0.50, 0.80) * (lum * 1.40 + 0.03 * day), day * sun_power * 0.76);
    let mie_horizon = horizon_scatter_color(fog_linear, sun_dir, ray_dir, sun_power);
    let haze_tone = mix(rayleigh_blue, mie_horizon, smoothstep(900.0, 4400.0, dist));

    let extended = mix(lit_linear, haze_tone, weight);
    return mix(mix(lit_linear, fog_linear, base_fog_factor), extended, saturate(extension));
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
        if refl_ray.y > 0.03 {
            let t_c = (CLOUD_ALTITUDE - max(world.y, 62.0)) / refl_ray.y;
            if t_c > 0.0 && t_c < 18000.0 {
                let c_cov = cloud_field_coarse(world.xz + refl_ray.xz * t_c, time)
                    * smoothstep(0.03, 0.15, refl_ray.y)
                    * exp(-t_c * 0.00014);
                let c_col = mix(
                    fog_linear * 0.85 + vec3<f32>(0.004, 0.007, 0.014),
                    mix(fog_linear, vec3<f32>(0.72, 0.80, 0.92) + sun_color(sun_dir) * (0.35 * sun_power), 0.78),
                    day,
                );
                refl_sky = mix(refl_sky, c_col, c_cov * 0.48);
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

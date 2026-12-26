// Procedural stylized water shader using the fixed client_only WaterInput contract.
// Uses analytical wave normals, Schlick Fresnel sky/planar blending, and subtle foam crests.

fn wave_height(p: vec2<f32>, t: f32) -> f32 {
    let w1 = sin(dot(p, vec2<f32>(0.78, 0.62)) * 1.45 + t * 1.35) * 0.055;
    let w2 = sin(dot(p, vec2<f32>(-0.54, 0.84)) * 2.35 - t * 1.85) * 0.032;
    let w3 = sin(dot(p, vec2<f32>(0.18, -0.98)) * 4.10 + t * 2.45) * 0.014;
    return w1 + w2 + w3;
}

fn shade_water(in: WaterInput) -> vec4<f32> {
    let eye = in.camera_pos - in.world_pos;
    let dist = length(eye);
    let view_dir = eye / max(dist, 1e-4);

    let face_cross = cross(dpdy(in.world_pos), dpdx(in.world_pos));
    let face_len = length(face_cross);
    let base_n = select(vec3<f32>(0.0, 1.0, 0.0), face_cross / max(face_len, 1e-6), face_len > 1e-6);

    let h = wave_height(in.world_pos.xz, in.time);
    let dx = dpdx(h);
    let dz = dpdy(h);
    let ripple_fade = 1.0 - smoothstep(24.0, 110.0, dist);
    let n = normalize(base_n + vec3<f32>(-dx * 12.0, 0.0, -dz * 12.0) * ripple_fade);

    let ndotv = max(dot(n, view_dir), 0.0);
    let fresnel = 0.06 + 0.94 * pow(1.0 - ndotv, 4.0);

    let deep = vec3<f32>(0.012, 0.075, 0.145) * max(in.vertex_color.rgb, vec3<f32>(0.25));
    let shallow = vec3<f32>(0.035, 0.24, 0.34);
    let base_water = mix(deep, shallow, smoothstep(-0.08, 0.09, h));

    let sun_dir = normalize(vec3<f32>(0.42, 0.72, 0.55));
    let half_v = normalize(sun_dir + view_dir);
    let spec = pow(max(dot(n, half_v), 0.0), 96.0) * 1.15;

    let sky_tint = mix(vec3<f32>(0.18, 0.38, 0.58), in.fog_color, 0.45);
    let refl = mix(sky_tint, in.planar_rgb, clamp(in.planar_weight, 0.0, 1.0));

    let foam = smoothstep(0.062, 0.098, h) * 0.28 * ripple_fade;
    let rgb = mix(base_water, refl, clamp(fresnel * 0.85, 0.0, 0.88)) + vec3<f32>(spec + foam);
    let alpha = mix(0.62, 0.96, max(fresnel, smoothstep(20.0, 75.0, dist)));
    return vec4<f32>(rgb, alpha);
}

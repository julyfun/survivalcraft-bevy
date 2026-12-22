import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};
import package::shaders::world_fog;

// Gradients of travelling waves. Fade each frequency before it aliases.
fn wave(p: vec2<f32>, k: vec2<f32>, speed: f32) -> vec2<f32> {
    let phase = dot(p, k);
    let visible = 1.0 - smoothstep(0.6, 2.8, fwidth(phase));
    return normalize(k) * (visible * cos(phase + globals.time * speed));
}

@fragment
fn fragment(in: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let p = in.world.xz;
    let eye = view.world_position.xyz - in.world;
    let v = normalize(eye);
    let face = normalize(cross(dpdy(in.world), dpdx(in.world)));
    let top = smoothstep(0.25, 0.95, face.y);
    // Negative fade is the near terrain's coverage during the horizon handoff.
    let horizon = select(0.0, 1.0 + in.fade / 255.0, in.fade < 0.0);
    let far = max(horizon, smoothstep(20.0, 110.0, length(eye)));
    let slope = wave(p, vec2<f32>(2.3, 1.4), 1.45) * 0.052
              + wave(p, vec2<f32>(-3.8, 5.1), 2.05) * 0.038
              + wave(p, vec2<f32>(9.2, -2.6), 2.8) * 0.025
              + wave(p, vec2<f32>(5.6, 16.7), 3.6) * 0.015;
    let ripple = slope * (1.0 - far) * top;
    let n = normalize(face + vec3<f32>(ripple.x, 0.0, ripple.y));
    let air = world_fog::terrain_fog(in);
    let reflected = reflect(-v, n);
    let grazing = 1.0 - saturate(dot(n, v));
    let fresnel = top * (1.0 - far) * (0.02 + 0.98 * pow(grazing, 5.0));

    // Vertex tint already includes climate, face shading and local light.
    let tint = in.color.rgb;
    let light = saturate(max(tint.g, tint.b) * 5.5);
    let water = mix(tint * vec3<f32>(1.0, 1.45, 1.35), tint, far);
    let sky = air.color.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.38, 0.67, 1.0),
                                  saturate(reflected.y)) * light;
    var glint = vec3<f32>(0.0);
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0];
        let alignment = saturate(dot(reflected, sun.direction_to_light));
        let strength = pow(alignment, 96.0) * top * light * (1.0 - far);
        glint = strength * 0.32 * sun.color.rgb / (sun.color.rgb + vec3<f32>(1200.0));
    }

    let opacity = mix(0.24 + 0.13 * (1.0 - top), 1.0, far);
    let alpha = mix(opacity, 1.0, fresnel);
    // Convert the reflected and transmitted contributions to straight alpha.
    let rgb = (mix(water * opacity, sky, fresnel) + glint) / alpha;
    return world_fog::apply(air, vec4<f32>(rgb, alpha), in.world, in.color.a);
}

//! Synchronous validation and WESL wrapping for the fixed `client_only` water shader slot.
use naga::{
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

pub const MAX_WATER_SHADER_BYTES: usize = 64 * 1024;

const WATER_INPUT_WGSL: &str = r#"
struct WaterInput {
    world_pos: vec3<f32>,
    camera_pos: vec3<f32>,
    uv: vec2<f32>,
    vertex_color: vec4<f32>,
    time: f32,
    fog_color: vec3<f32>,
    fog_factor: f32,
    planar_rgb: vec3<f32>,
    planar_weight: f32,
}
"#;

const VALIDATE_ENTRY_WGSL: &str = r#"
@fragment
fn _sc_validate_entry() -> @location(0) vec4<f32> {
    var input: WaterInput;
    input.world_pos = vec3<f32>(0.0);
    input.camera_pos = vec3<f32>(0.0);
    input.uv = vec2<f32>(0.0);
    input.vertex_color = vec4<f32>(1.0);
    input.time = 0.0;
    input.fog_color = vec3<f32>(0.0);
    input.fog_factor = 0.0;
    input.planar_rgb = vec3<f32>(0.0);
    input.planar_weight = 0.0;
    return shade_water(input);
}
"#;

const FORBIDDEN_KEYWORDS: &[&str] = &["import", "enable", "requires", "override", "alias"];
const FORBIDDEN_ATTRS: &[&str] = &["group", "binding", "fragment", "vertex", "compute", "if"];

fn strip_comments(source: &str) -> Result<String, String> {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    let mut block_depth = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        if block_depth > 0 {
            if b == b'/' && next == Some(b'*') {
                block_depth += 1;
                out.push_str("  ");
                i += 2;
            } else if b == b'*' && next == Some(b'/') {
                block_depth -= 1;
                out.push_str("  ");
                i += 2;
            } else if b == b'\n' {
                out.push('\n');
                i += 1;
            } else {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        if b == b'/' && next == Some(b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        if b == b'/' && next == Some(b'*') {
            block_depth = 1;
            out.push_str("  ");
            i += 2;
            continue;
        }
        let Some(ch) = source[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    if block_depth > 0 {
        return Err("unclosed block comment".into());
    }
    Ok(out)
}

fn check_tokens(stripped: &str) -> Result<(), String> {
    if stripped.contains('#') {
        return Err("preprocessor directives ('#') are not allowed".into());
    }
    let bytes = stripped.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'@' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            let attr = &stripped[start..end];
            if FORBIDDEN_ATTRS.contains(&attr) {
                return Err(format!("forbidden attribute '@{attr}'"));
            }
            i = end;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            let mut end = start + 1;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            let ident = &stripped[start..end];
            if FORBIDDEN_KEYWORDS.contains(&ident) {
                return Err(format!("forbidden keyword '{ident}'"));
            }
            i = end;
            continue;
        }
        i += 1;
    }
    Ok(())
}

const RESERVED_SYMBOLS: &[&str] = &[
    "fragment",
    "_sc_validate_entry",
    "globals",
    "view",
    "planar",
    "world_fog",
];

/// Read a shader file up to `MAX_WATER_SHADER_BYTES + 1` bytes so oversized files never allocate unbounded memory.
pub fn read_bounded(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut buf = Vec::new();
    file.take(MAX_WATER_SHADER_BYTES as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if buf.len() > MAX_WATER_SHADER_BYTES {
        return Err(format!("water.wesl exceeds {MAX_WATER_SHADER_BYTES} bytes"));
    }
    Ok(buf)
}

fn reject_disallowed_stmts(stmts: &[naga::Statement]) -> Result<(), String> {
    for stmt in stmts {
        match stmt {
            naga::Statement::Loop { .. } => {
                return Err("water.wesl must not contain loops".into());
            }
            naga::Statement::Kill => {
                return Err("water.wesl must not use 'discard'".into());
            }
            naga::Statement::Block(block) => reject_disallowed_stmts(block)?,
            naga::Statement::If { accept, reject, .. } => {
                reject_disallowed_stmts(accept)?;
                reject_disallowed_stmts(reject)?;
            }
            naga::Statement::Switch { cases, .. } => {
                for case in cases {
                    reject_disallowed_stmts(&case.body)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Validates a mod-provided `assets/shaders/water.wesl` synchronously with `naga`
/// and wraps it inside the engine's fixed terrain water WESL fragment shader.
pub fn validate_and_wrap(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_WATER_SHADER_BYTES {
        return Err(format!(
            "water.wesl exceeds {MAX_WATER_SHADER_BYTES} bytes (got {})",
            bytes.len()
        ));
    }
    let source =
        std::str::from_utf8(bytes).map_err(|e| format!("water.wesl is not valid UTF-8: {e}"))?;
    let stripped = strip_comments(source)?;
    check_tokens(&stripped)?;

    let validation_src = format!("{WATER_INPUT_WGSL}\n{stripped}\n{VALIDATE_ENTRY_WGSL}");
    let module = wgsl::parse_str(&validation_src).map_err(|e| e.emit_to_string(&validation_src))?;
    if module.entry_points.len() != 1 {
        return Err("water.wesl must not declare shader entry points".into());
    }
    if !module.global_variables.is_empty() {
        return Err("water.wesl must not declare global variables or resource bindings".into());
    }
    if module.functions.iter().any(|(_, f)| {
        f.name
            .as_deref()
            .is_some_and(|n| RESERVED_SYMBOLS.contains(&n))
    }) || module.constants.iter().any(|(_, c)| {
        c.name
            .as_deref()
            .is_some_and(|n| RESERVED_SYMBOLS.contains(&n))
    }) || module.types.iter().any(|(_, t)| {
        t.name
            .as_deref()
            .is_some_and(|n| RESERVED_SYMBOLS.contains(&n))
    }) {
        return Err("water.wesl must not declare reserved engine symbol names".into());
    }
    for (_, func) in module.functions.iter() {
        reject_disallowed_stmts(&func.body)?;
    }
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .map_err(|e| e.emit_to_string(&validation_src))?;

    Ok(format!(
        r#"import bevy_pbr::render::mesh_view_bindings::{{globals, view}};
import package::shaders::{{reflection as planar, world_fog}};
{WATER_INPUT_WGSL}
{stripped}

@fragment
fn fragment(surface: world_fog::TerrainSurface) -> @location(0) vec4<f32> {{
    if planar::is_mirror_view(view.world_position.y) {{
        discard;
    }}
    let air = world_fog::terrain_fog(surface);
    let fog_factor = world_fog::factor(air, view.world_position.xyz, surface.world);
    var planar_rgb = vec3<f32>(0.0);
    var planar_weight = 0.0;
    if planar::reflection_data.params.y > 0.5
        && abs(surface.world.y - planar::reflection_data.params.x) < 1.25
    {{
        let sample = planar::sample_planar(surface.world, vec2<f32>(0.0), 0.06);
        planar_rgb = sample.rgb;
        planar_weight = sample.a;
    }}
    let input = WaterInput(
        surface.world,
        view.world_position.xyz,
        surface.uv,
        surface.color,
        globals.time,
        air.color.rgb,
        fog_factor,
        planar_rgb,
        planar_weight,
    );
    let shaded = shade_water(input);
    let rgb = mix(max(shaded.rgb, vec3<f32>(0.0)), air.color.rgb, fog_factor);
    return vec4<f32>(rgb, clamp(shaded.a, 0.0, 1.0));
}}
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_water_shader_validates_and_wraps() {
        let path = std::path::Path::new(env!("SC_WORKSPACE_ROOT"))
            .join("examples/water_shader_mod/package/assets/shaders/water.wesl");
        let bytes = std::fs::read(&path).unwrap();
        let wrapped = validate_and_wrap(&bytes).expect("example water.wesl should be valid");
        assert!(wrapped.contains("fn fragment(surface: world_fog::TerrainSurface)"));
        assert!(wrapped.contains("shade_water(input)"));
    }

    #[test]
    fn invalid_water_shaders_are_rejected_without_panicking() {
        let cases: &[(&str, &str)] = &[
            (
                "binding",
                "@group(0) @binding(0) var<uniform> x: f32;\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(x); }",
            ),
            (
                "import",
                "import bevy_pbr::foo;\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(0.0); }",
            ),
            (
                "entry_point",
                "@fragment fn hijack() -> @location(0) vec4<f32> { return vec4<f32>(0.0); }\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(0.0); }",
            ),
            (
                "private_global",
                "var<private> leaky: f32 = 1.0;\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(leaky); }",
            ),
            (
                "wrong_return_type",
                "fn shade_water(in: WaterInput) -> vec3<f32> { return in.fog_color; }",
            ),
            (
                "syntax_error",
                "fn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(; }",
            ),
            (
                "reserved_fragment_fn",
                "fn fragment() {}\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(0.0); }",
            ),
            (
                "reserved_import_name",
                "fn world_fog() -> f32 { return 0.0; }\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(world_fog()); }",
            ),
            (
                "loop_stmt",
                "fn shade_water(in: WaterInput) -> vec4<f32> { var s = 0.0; for (var i = 0; i < 4; i++) { s += 0.1; } return vec4<f32>(s); }",
            ),
            (
                "discard_stmt",
                "fn shade_water(in: WaterInput) -> vec4<f32> { if in.fog_factor > 0.5 { discard; } return vec4<f32>(0.0); }",
            ),
            (
                "alias_keyword",
                "alias world_fog = vec4<f32>;\nfn shade_water(in: WaterInput) -> vec4<f32> { return world_fog(0.0); }",
            ),
            (
                "helper_switch_loop",
                "fn helper(x: i32) -> f32 { switch x { default: { loop { break; } } } return 0.0; }\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(helper(0)); }",
            ),
            (
                "unclosed_comment",
                "/* oops\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(0.0); }",
            ),
            (
                "preprocessor",
                "#ifdef FOO\n#endif\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(0.0); }",
            ),
        ];
        for (name, src) in cases {
            assert!(
                validate_and_wrap(src.as_bytes()).is_err(),
                "expected case '{name}' to be rejected"
            );
        }

        // Forbidden words inside comments must be stripped cleanly.
        let commented = "// import @binding @fragment\n/* var<private> x: f32; */\nfn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(0.1, 0.3, 0.6, 0.7); }";
        assert!(validate_and_wrap(commented.as_bytes()).is_ok());

        // Exact 64 KiB boundary passes; 64 KiB + 1 fails cleanly.
        let base = "fn shade_water(in: WaterInput) -> vec4<f32> { return vec4<f32>(0.1, 0.3, 0.6, 0.7); }";
        let mut exact = vec![b' '; MAX_WATER_SHADER_BYTES];
        exact[..base.len()].copy_from_slice(base.as_bytes());
        assert!(validate_and_wrap(&exact).is_ok());
        exact.push(b' ');
        assert!(validate_and_wrap(&exact).is_err());
    }
}

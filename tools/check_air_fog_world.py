"""Check actual authority-driven world fog without shader parameter injection."""
import json
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
data = json.loads((ROOT / "validation/air-fog-world-native.json").read_text())
fog = data["fog"]
inp = data["input"]
image = np.asarray(Image.open(ROOT / "validation/air-fog-world-native.png").convert("RGBA"))
rgb = np.array(fog["color"][:3]) / 255
color = np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)
checks = {
    "native_production_authority": data["native_gpu_capture"] and data["production_authority"],
    "no_render_uniform_injection": not data["render_uniform_injection"],
    "authority_started_fog": data["weather"]["fog_intensity"] == 1 and data["weather"]["fog_seed"] == 0,
    "view_uses_authority_weather": inp["intensity"] == data["weather"]["fog_intensity"] and inp["progress"] == data["weather"]["fog_progress"] and inp["seed"] == data["weather"]["fog_seed"],
    "eye_is_inside_moving_height_layer": fog["bottom"] < data["eye"][1] < fog["top"],
    "production_terrain_material_present": len(data["material_uniforms"]) > 0 and data["height_enabled"],
    "all_actual_material_uniforms_match": all(np.allclose(m["color"], [*color, 1], atol=2e-7, rtol=0)
        and np.allclose(m["haze"], [fog["start"], fog["density"], fog["vertical"], 1], atol=1e-7, rtol=0)
        and np.allclose(m["layer"], [fog["bottom"], fog["top"], fog["fog_density"], int(m["model"])], atol=1e-7, rtol=0)
        for m in data["material_uniforms"]),
    "source_gltf_models_wrapped": data["world_models"]["wrapped_model_meshes"] > 0 and data["world_models"]["valid_source_links_and_fragment_alpha_fog"] == data["world_models"]["wrapped_model_meshes"],
    "server_creatures_and_leg_animation": data["world_models"]["server_creatures"] >= 2 and data["world_models"]["animated_legs"] >= 8,
    "first_person_excludes_world_fog": data["world_models"]["first_person_materials"] == 2 and data["world_models"]["first_person_fog_disabled"],
    "real_camera_uses_original_fog_color": bool(np.allclose(data["camera_color"], [*rgb, 1], atol=1e-7, rtol=0)),
    "opaque_native_world": image.shape == (720, 1180, 4) and bool((image[..., 3] == 255).all()),
    "hud_and_world_have_visible_detail": bool(image[615:700, 350:800, :3].std() > 20 and image[100:600, :, :3].std() > 5),
}
result = {"checks": checks, "maximum_linear_color_error": max(float(abs(np.array(m["color"][:3])-color).max()) for m in data["material_uniforms"]), "scope": "Actual production local authority, replicated terrain/weather, camera and terrain material uniforms; fixed isolated fog event, ordinary stationary input. Linear-color check allows 2e-7 for Bevy f32 conversion versus independent f64 calculation. Not original full-scene pixels."}
(ROOT / "validation/air-fog-world-checks.json").write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps(result, indent=2))
assert all(checks.values())

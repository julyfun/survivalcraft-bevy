//! Regression against actual XML-loaded backgrounds, including the old clear-key error.
#[test]
fn six_original_inventory_backgrounds_and_opaque_raster() {
    use sc_ui_hud::inventory_skin::{raster, shapes};
    use std::io::Read;
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/inventory-panel24/reference.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .unwrap();
    let source: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let panels = source["panels"].as_array().unwrap();
    assert_eq!(panels.len(), 6);
    let actual = shapes()
        .unwrap()
        .iter()
        .find(|s| s.name == "inventory-panel")
        .unwrap();
    for panel in panels {
        assert_eq!(panel["size"], serde_json::json!(actual.size));
        assert_eq!(
            panel["center_color"],
            serde_json::json!([181, 172, 154, 255])
        );
        let vertices: Vec<[f32; 6]> = serde_json::from_value(panel["vertices"].clone()).unwrap();
        let indices: Vec<usize> = serde_json::from_value(panel["indices"].clone()).unwrap();
        assert_eq!(vertices, actual.vertices);
        assert_eq!(indices, actual.indices);
    }
    let (image, origin, size) = raster(actual);
    let pixel = |x: usize, y: usize| {
        let index =
            ((y as f32 - origin.y) as usize * size.x as usize + (x as f32 - origin.x) as usize) * 4;
        &image.data.as_ref().unwrap()[index..index + 4]
    };
    for (x, y) in [(300, 190), (80, 360), (530, 360)] {
        assert_eq!(pixel(x, y), [108, 103, 92, 255]);
    }
    let historical = shapes()
        .unwrap()
        .iter()
        .find(|s| s.name == "panel")
        .unwrap();
    let (legacy, legacy_origin, legacy_size) = raster(historical);
    let index = (((190. - legacy_origin.y) as usize * legacy_size.x as usize)
        + (300. - legacy_origin.x) as usize)
        * 4;
    assert_eq!(
        &legacy.data.as_ref().unwrap()[index..index + 4],
        [0, 0, 0, 32]
    );
    std::fs::write(
        "validation/inventory-panel-source-report.json",
        serde_json::to_vec_pretty(&serde_json::json!({
            "actual_xml_loaded_panels": panels.len(),
            "vertices": panels.len() * actual.vertices.len(),
            "indices": panels.len() * actual.indices.len(),
            "differences": 0,
            "corrected_raster_rgba": [108, 103, 92, 255],
            "historical_transparent_center_reproduced": true,
            "historical_raster_rgba": [0, 0, 0, 32],
            "original_framebuffer_compared": false,
        }))
        .unwrap(),
    )
    .unwrap();
}

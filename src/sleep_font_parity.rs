//! Original 18/32 font execution shares the established font geometry comparison.
#[test]
fn actual_original_sleep_font_and_draw_geometry() {
    let report = crate::inventory_presentation_parity::verify_source(
        include_bytes!("../tests/fixtures/sleep-font24/reference.json.gz"),
        "validation/sleep-font-source-report.json",
    )
    .unwrap();
    assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    assert_eq!(report["text_cases"], 48);
}

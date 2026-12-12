use sc_world::world_browser::{self as browser, Settings, Text};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Enter {
    before: u64,
    after: u64,
    settings: Settings,
}
#[derive(Deserialize)]
struct Return {
    from_options: bool,
    before: u64,
    after: u64,
    same_settings: bool,
    settings: Settings,
}
#[derive(Deserialize)]
struct New {
    name_input: Vec<u16>,
    seed_input: Vec<u16>,
    mode: u8,
    focused: bool,
    name: Vec<u16>,
    seed: Vec<u16>,
    name_maximum: usize,
    seed_maximum: usize,
    play_visible: bool,
    error_visible: bool,
    blank_seed_visible: bool,
    mode_label: String,
    starting_label: String,
    description: String,
}
#[derive(Deserialize)]
struct Modify {
    original_mode: u8,
    requested_mode: u8,
    name_input: Vec<u16>,
    name: Vec<u16>,
    mode: u8,
    mode_enabled: bool,
    apply_enabled: bool,
    upload_enabled: bool,
    error_visible: bool,
    description_visible: bool,
    seed_label: String,
}
#[derive(Deserialize)]
struct Reset {
    before: Settings,
    original: Option<Settings>,
    after: Settings,
}
#[derive(Deserialize)]
struct Field {
    field: String,
    live_changed: bool,
    saved_full: Settings,
    saved_live: Value,
}
#[derive(Deserialize)]
struct Click {
    mode: u8,
    before: Settings,
    after: Settings,
    create_error: String,
    hresult: i32,
    private_directory_created: bool,
}
#[derive(Deserialize)]
struct Start {
    mode: u8,
    label: String,
}
#[derive(Deserialize)]
struct Reference {
    new_modes: Vec<u8>,
    edit_modes: Vec<u8>,
    mode_names: Vec<String>,
    starting_modes: Vec<String>,
    default_settings: Settings,
    new_world_names_count: usize,
    generated_names: Vec<Enter>,
    options_returns: Vec<Return>,
    starting_clicks: Vec<Start>,
    new_cases: Vec<New>,
    modify_cases: Vec<Modify>,
    resets: Vec<Reset>,
    field_cases: Vec<Field>,
    play_clicks: Vec<Click>,
    full_save_fields: Vec<String>,
    live_save_fields: Vec<String>,
}
fn equal_data(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| equal_data(v, w)))
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal_data(a, b))
        }
        _ => a == b,
    }
}
#[test]
fn original_world_forms_options_and_live_save_contract() {
    let source: Reference = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "worldbrowser24/reference.json"
    ))
    .unwrap();
    assert_eq!(browser::NEW_MODES.as_slice(), source.new_modes);
    assert_eq!(browser::EDIT_MODES.as_slice(), source.edit_modes);
    assert_eq!(
        sc_world::world_rules::Mode::ALL.map(sc_world::world_rules::Mode::name),
        source.mode_names.as_slice()
    );
    assert_eq!(["Easy", "Medium", "Hard"], source.starting_modes.as_slice());
    assert_eq!(Settings::default(), source.default_settings);
    let assets = sc_server::dedicated::find_assets().unwrap().join("imported");
    let count = std::fs::read_to_string(assets.join("NewWorldNames.txt"))
        .unwrap()
        .split(['\r', '\n'])
        .filter(|s| !s.is_empty())
        .count();
    assert_eq!(count, source.new_world_names_count);
    let mut random = sc_core::noise::Random::new(42);
    let mut settings = Settings::default();
    for (i, c) in source.generated_names.iter().enumerate() {
        assert_eq!(random.state(), c.before, "Enter {i} before");
        settings.enter_new(false, &mut random);
        assert_eq!(random.state(), c.after, "Enter {i} after");
        assert_eq!(settings, c.settings, "Enter {i}");
    }
    settings.name = "Draft kept".into();
    settings.seed = "keep seed".into();
    settings.mode = 0;
    for c in &source.options_returns {
        let before = settings.clone();
        assert_eq!(random.state(), c.before);
        settings.enter_new(c.from_options, &mut random);
        assert_eq!(settings, c.settings);
        assert_eq!(random.state(), c.after);
        assert_eq!(c.from_options, c.same_settings);
        if c.same_settings {
            assert_eq!(settings, before);
        }
    }
    let mut settings = Settings::default();
    for c in &source.starting_clicks {
        settings.cycle_start();
        assert_eq!(settings.starting_position, c.mode);
        assert_eq!(settings.start_label(), c.label);
    }
    let text = std::fs::read_to_string(assets.join("Strings.xml")).unwrap();
    let strings = roxmltree::Document::parse(&text).unwrap();
    for (i, c) in source.new_cases.iter().enumerate() {
        let mut settings = Settings {
            mode: c.mode,
            ..Default::default()
        };
        settings.name.set(&c.name_input);
        settings.seed.set(&c.seed_input);
        assert_eq!(settings.name.0, c.name, "new {i} name");
        assert_eq!(settings.seed.0, c.seed, "new {i} seed");
        assert_eq!(browser::TEXT_LIMIT, c.name_maximum);
        assert_eq!(browser::TEXT_LIMIT, c.seed_maximum);
        let status = settings.new_status(c.focused);
        assert_eq!(status.play_visible, c.play_visible, "new {i} play");
        assert_eq!(status.error_visible, c.error_visible, "new {i} error");
        assert_eq!(
            status.blank_seed_visible, c.blank_seed_visible,
            "new {i} hint"
        );
        assert_eq!(settings.mode_label(), c.mode_label);
        assert_eq!(settings.start_label(), c.starting_label);
        let key = format!("GameMode.{}.Description", settings.mode_label());
        let description = strings
            .descendants()
            .find(|n| n.attribute("Name") == Some(key.as_str()))
            .unwrap()
            .text()
            .unwrap();
        assert_eq!(description, c.description);
    }
    for (i, c) in source.modify_cases.iter().enumerate() {
        let original = Settings {
            mode: c.original_mode,
            name: "World 42".into(),
            seed: "Original seed".into(),
            ..Default::default()
        };
        let mut edited = original.clone();
        if original.mode != 4 {
            edited.mode = c.requested_mode;
        }
        edited.name.set(&c.name_input);
        assert_eq!(edited.name.0, c.name, "modify {i} name");
        assert_eq!(edited.mode, c.mode, "modify {i} mode");
        assert_eq!(String::from_utf16(&edited.seed.0).unwrap(), c.seed_label);
        let status = edited.modify_status(&original);
        assert_eq!(
            status.mode_enabled, c.mode_enabled,
            "modify {i} mode enabled"
        );
        assert_eq!(status.apply_enabled, c.apply_enabled, "modify {i} apply");
        assert_eq!(status.upload_enabled, c.upload_enabled, "modify {i} upload");
        assert_eq!(status.error_visible, c.error_visible, "modify {i} error");
        assert_eq!(
            status.description_visible, c.description_visible,
            "modify {i} description"
        );
    }
    for (i, c) in source.resets.iter().enumerate() {
        let mut settings = c.before.clone();
        settings.reset_non_creative(c.original.as_ref());
        assert_eq!(settings, c.after, "reset {i}");
    }
    let original = Settings {
        name: "World 42".into(),
        ..Default::default()
    };
    for c in &source.field_cases {
        assert_eq!(
            !original.live_equal(&c.saved_full),
            c.live_changed,
            "field {}",
            c.field
        );
        let mut actual = serde_json::to_value(&c.saved_full).unwrap();
        actual
            .as_object_mut()
            .unwrap()
            .retain(|k, _| browser::LIVE_FIELDS.contains(&k.as_str()));
        assert!(
            equal_data(&actual, &c.saved_live),
            "live save field {}: {actual}",
            c.field
        );
    }
    for c in &source.play_clicks {
        let mut settings = c.before.clone();
        assert_eq!(settings.mode, c.mode);
        settings.setup_players();
        assert_eq!(settings, c.after);
        assert_eq!(c.create_error, "System.InvalidOperationException");
        assert_eq!(c.hresult, -2147009196);
        assert!(
            !c.private_directory_created,
            "Source unexpectedly created a world; update scope evidence"
        );
    }
    let all = serde_json::to_value(Settings::default()).unwrap();
    let full: std::collections::BTreeSet<_> = all
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        full,
        source.full_save_fields.iter().map(String::as_str).collect()
    );
    let live: std::collections::BTreeSet<_> = browser::LIVE_FIELDS.into_iter().collect();
    assert_eq!(
        live,
        source.live_save_fields.iter().map(String::as_str).collect()
    );
    // Invalid UTF-16 is kept through the original 14-unit form boundary. It is
    // never silently converted into a different JSON seed/name on serialization.
    for c in &source.new_cases {
        for units in [&c.name, &c.seed] {
            if String::from_utf16(units).is_err() {
                assert!(serde_json::to_vec(&Text(units.clone())).is_err());
            }
        }
    }
    let report = serde_json::json!({"new_world_frames":source.new_cases.len(),"modify_world_frames":source.modify_cases.len(),"factory_enters":source.generated_names.len(),"options_returns":source.options_returns.len(),"starting_clicks":source.starting_clicks.len(),"noncreative_resets":source.resets.len(),"settings_field_probes":source.field_cases.len(),"setup_players_prefix_clicks":source.play_clicks.len(),"full_save_fields":full.len(),"live_save_fields":live.len(),"differences":0,"live_launcher_integration":false,"successful_original_world_file_create_or_seed_conversion_execution":false,"physical_input_or_original_framebuffer_claimed":false});
    std::fs::write(
        "validation/world-browser-source-report.json",
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
}

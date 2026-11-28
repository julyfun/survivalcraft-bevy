//! Explicit isolated presentation replay. No Core or replica inventory writes.
use crate::{Page, Session, bitmap_ui::BitmapText, i18n::I18n};
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    text::TextLayoutInfo,
};
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    stage: u8,
    frames: u32,
    pending: bool,
    states: Vec<serde_json::Value>,
    font: Option<Handle<Font>>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
pub fn drive(
    mut state: ResMut<Capture>,
    mut game: ResMut<Session>,
    mut locale: ResMut<I18n>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if !state.enabled || state.pending {
        return;
    }
    if state.frames == 0 {
        match state.stage {
            0 | 5 => game.open_bench(2),
            1 => {
                locale.cycle().unwrap();
                game.open_bench(2);
            }
            2 => {
                game.playing = false;
                game.page = Page::Settings;
            }
            3 => game.page = Page::Help,
            4 => {
                game.page = Page::Settings;
                keys.press(KeyCode::KeyL);
            }
            _ => return,
        }
    }
    state.frames += 1;
}
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    locale: Res<I18n>,
    texts: Query<(
        &Text,
        &TextLayoutInfo,
        Option<&crate::i18n::UnicodeFallback>,
    )>,
    labels: Query<(&BitmapText, &ComputedNode)>,
    assets: Res<AssetServer>,
) {
    if !state.enabled || state.pending || state.frames < 90 {
        return;
    }
    let font = state
        .font
        .get_or_insert_with(|| assets.load::<Font>(locale.unicode_font().to_owned()))
        .clone();
    if !assets.is_loaded_with_dependencies(font.id()) {
        return;
    }
    let stage = state.stage;
    let rendered:Vec<_>=texts.iter().filter(|(t,_,_)|crate::i18n::needs_unicode(&t.0)).map(|(t,l,_)|serde_json::json!({"text":t.0,"glyphs":l.glyphs.len(),"size":l.size.to_array()})).collect();
    assert!(
        locale.code() != "zh-CN"
            || rendered
                .iter()
                .any(|r| r["glyphs"].as_u64().unwrap_or(0) > 0),
        "No rendered Chinese glyphs"
    );
    let inventory = serde_json::to_value(&game.inventory).unwrap();
    if let Some(first) = state.states.first() {
        assert_eq!(
            inventory, first["inventory"],
            "Language changed replicated inventory"
        );
    }
    state.states.push(serde_json::json!({"stage":stage,"locale":locale.code(),"inventory":inventory,"unicode_layouts":rendered,"fallback_font_nodes":texts.iter().filter(|(_,_,m)|m.is_some()).count(),"bitmap_labels":labels.iter().map(|(t,n)|serde_json::json!({"text":t.value,"size":n.size().to_array()})).collect::<Vec<_>>()}));
    state.pending = true;
    commands
        .spawn(Screenshot::primary_window())
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let name = [
        "en-inventory",
        "zh-inventory",
        "zh-settings",
        "zh-help",
        "en-settings",
        "en-inventory-restored",
    ][usize::from(state.stage)];
    event
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .save(format!("validation/i18n-{name}.png"))
        .unwrap();
    state.stage += 1;
    state.frames = 0;
    state.pending = false;
    if state.stage == 6 {
        let r = serde_json::json!({"scripted_presentation_replay":true,"physical_input_claimed":false,"hidden_private_window":true,"settings_L_used_production_input_handler":true,"client_preferences_written":false,"server_or_inventory_injection":false,"replicated_inventory_unchanged":true,"states":state.states});
        std::fs::write(
            "validation/i18n-native-report.json",
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        state.enabled = false;
        exit.write(AppExit::Success);
    }
}

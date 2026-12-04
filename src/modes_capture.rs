//! Hidden private GPU audit: readonly replicas and normal Input/Save intents only.
use crate::{
    Session,
    client::Client,
    protocol::{Input, Intent},
    world_rules::DeathAction,
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
#[derive(Resource, Default)]
pub struct Capture {
    pub enabled: bool,
    phase: u8,
    ready_frames: u32,
    saved_before: u64,
    report: Option<serde_json::Value>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Default::default()
        }
    }
}
#[derive(Component)]
struct Shot(String, bool);
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    time: Res<Time>,
    mut client: ResMut<Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled {
        return;
    }
    assert!(time.elapsed_secs() < 40., "Hidden mode audit timed out");
    let mut input = Input {
        active: true,
        yaw: 0.,
        ..Default::default()
    };
    if state.phase == 0 && time.elapsed_secs() > 3. {
        input.axes = [1., 0., 0.];
        if game.health == 0. {
            state.phase = 1;
            input.axes = [0.; 3];
        }
    }
    if state.phase >= 2 {
        input.active = false;
    }
    client.input = input;
    if state.phase == 3 {
        if game.rules.respawn_action() == DeathAction::RestartAdventure {
            client.queue(Intent::Respawn);
            state.ready_frames = 0;
            state.phase = 6;
        } else {
            state.phase = 7;
        }
    }
    if state.phase == 7 {
        state.saved_before = client.saves_received;
        client.queue(Intent::Save);
        state.phase = 4;
    }
    if state.phase == 4 && client.saves_received > state.saved_before {
        let Some(report) = crate::capture_output::require_option(
            &mut exit,
            "Cannot get report for modes capture",
            state.report.as_mut(),
        ) else {
            return;
        };
        report["saved"] = serde_json::json!(true);
        let Some(name) = crate::capture_output::require_option(
            &mut exit,
            "Missing mode capture filename",
            report["artifact"].as_str(),
        ) else {
            return;
        };
        if !crate::capture_output::json_line(&mut exit, format!("validation/{name}.json"), report) {
            return;
        }
        state.phase = 5;
        exit.write(AppExit::Success);
    }
}
#[allow(clippy::too_many_arguments)] // Bevy presentation resources.
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    locale: Res<crate::i18n::I18n>,
    client: Res<Client>,
    message: Single<(&Text, &Visibility, &TextFont), With<crate::health_view::Message>>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    fonts: Res<Assets<Font>>,
    landscape: Res<crate::render::Landscape>,
    camera: Single<&Transform, With<crate::Player>>,
    mut exit: MessageWriter<AppExit>,
) {
    if state.enabled
        && state.phase == 6
        && game.health == 1.
        && client.world_resets > 0
        && landscape.meshes.len() >= 20
    {
        assert_eq!(*message.1, Visibility::Hidden);
        assert_eq!(cursor.grab_mode, CursorGrabMode::None);
        state.ready_frames += 1;
        if state.ready_frames >= 30 {
            let Some(report) = crate::capture_output::require_option(
                &mut exit,
                "Missing mode capture report",
                state.report.as_mut(),
            ) else {
                return;
            };
            let Some(artifact) = crate::capture_output::require_option(
                &mut exit,
                "Missing mode capture filename",
                report["artifact"].as_str(),
            ) else {
                return;
            };
            let shot = unique_shot(&format!("{artifact}-restored"));
            report["restored"] = serde_json::json!({"image":format!("{shot}.png"),"health":game.health,"elapsed":game.elapsed,"world_resets":client.world_resets,"terrain_meshes":landscape.meshes.len(),"camera":camera.translation.to_array(),"complete_visual_project_reset_claimed":false});
            commands
                .spawn((Screenshot::primary_window(), Shot(shot, true)))
                .observe(captured);
            state.phase = 2;
        }
        return;
    }
    if !state.enabled || state.phase != 1 || *message.1 != Visibility::Visible {
        return;
    }
    let Some(life) = game.life.as_ref().filter(|life| life.respawn_ready) else {
        return;
    };
    state.ready_frames += 1;
    if state.ready_frames < 30 {
        return;
    }
    let action = locale.text(match game.rules.respawn_action() {
        DeathAction::Menu => "ui-death-cruel",
        DeathAction::RestartAdventure => "ui-death-restart",
        DeathAction::Respawn => "ui-death-respawn",
    });
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("cause", life.cause.as_str());
    args.set("action", action);
    assert_eq!(message.0.0, locale.format("ui-death-message", Some(&args)));
    assert_eq!(cursor.grab_mode, CursorGrabMode::None);
    let unicode = crate::i18n::needs_unicode(&message.0.0);
    let font_path = if unicode {
        let Some(handle) = crate::capture_output::require_option(
            &mut exit,
            "Localized death message lacks configured Unicode fallback",
            crate::native_fonts::asset(&message.2.font, locale.unicode_font()),
        ) else {
            return;
        };
        if !fonts.contains(handle.id()) {
            return;
        }
        let Some(path) = crate::capture_output::require_option(
            &mut exit,
            "Localized death message font lacks an asset path",
            handle.path(),
        ) else {
            return;
        };
        path.to_string()
    } else {
        "Original Pericles bitmap font".into()
    };
    let artifact = format!("modes-ui-{}-{}", game.rules.mode.name(), locale.code());
    let shot = unique_shot(&artifact);
    state.report = Some(
        serde_json::json!({"artifact":artifact,"image":format!("{shot}.png"),"mode":game.rules.mode,"locale":locale.code(),"text":message.0.0,"font":font_path,"rules":game.rules,"life":game.life,"tick":client.tick,"server_health":game.health,"scripted_normal_input_and_GPU":true,"physical_input_claimed":false,"post_runtime_core_inventory_or_pose_injection":false,"native_cursor_grab":"None","saved":false}),
    );
    commands
        .spawn((Screenshot::primary_window(), Shot(shot, false)))
        .observe(captured);
    state.phase = 2;
}
fn unique_shot(artifact: &str) -> String {
    // Windows previewers may map an image. Never truncate or replace a previously viewed PNG.
    let stamp = crate::capture_output::timestamp_nanos();
    format!("{artifact}-{stamp}")
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(captured_shot) = shots.get(event.entity) else {
        crate::capture_output::fail(&mut exit, "Screenshot destination is missing");
        return;
    };
    if !crate::capture_output::screenshot(
        &mut exit,
        format!("validation/{}.png", captured_shot.0),
        &event.image,
    ) {
        return;
    }
    state.phase = if captured_shot.1 { 7 } else { 3 };
}
